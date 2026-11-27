//! Rust port of `upstream/neovim/runtime/lua/vim/filetype/detect.lua` and the
//! 13 inline detection closures from `upstream/neovim/runtime/lua/vim/filetype.lua`.

use super::lua_pat::{self, find, find_any, gsub, match_first};
use super::{BufferEffect, BufferLines, FiletypeHost, FiletypeMatch, FiletypeRegistry, GlobalVal};

/// Metadata for a parent pattern in `PATTERN_PARENTS`.
#[derive(Debug, Clone, Copy)]
pub struct PatternMeta {
    pub pattern: &'static str,
    pub has_env: bool,
    pub has_slash: bool,
}

/// A step inside `detect_seq(...)`.
#[derive(Debug, Clone, Copy)]
pub enum SeqStep {
    Static(&'static str),
    Detect(DetectFn),
}

/// Static action associated with a built-in extension, filename, or pattern rule.
#[derive(Debug, Clone, Copy)]
pub enum RuleAction {
    Static(&'static str),
    Detect(DetectFn),
    NoExt,
    Line1 {
        pat: &'static str,
        on_match: Option<&'static str>,
        on_miss: Option<&'static str>,
    },
    Seq(&'static [SeqStep]),
    StarSetfStatic(&'static str),
    StarSetfDetect(DetectFn),
}

/// A compiled pattern rule in `PATTERN_POS` or `PATTERN_NEG`.
#[derive(Debug, Clone, Copy)]
pub struct PatternRule {
    pub parent_idx: u16,
    pub pattern: &'static str,
    pub has_env: bool,
    pub has_slash: bool,
    pub action: RuleAction,
    pub priority: i32,
}

/// Every built-in detection function referenced from `filetype.lua`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DetectFn {
    App,
    Asm,
    Asp,
    Bas,
    Bash,
    Bindzone,
    Cfg,
    Change,
    Changelog,
    Cl,
    Class,
    Cls,
    Cmd,
    Control,
    Copyright,
    Cpp,
    Csh,
    Dat,
    Decl,
    Def,
    Dep3patch,
    Dsp,
    Dtrace,
    E,
    Edn,
    Ent,
    Euphoria,
    Ex,
    F,
    Foam,
    Frm,
    Fs,
    FvwmV1,
    FvwmV2,
    Git,
    Haredoc,
    Header,
    Html,
    Hw,
    I,
    Idl,
    Inc,
    Inp,
    Install,
    Int,
    Ksh,
    Ll,
    Log,
    Lpc,
    Lsl,
    M,
    M4,
    Mac,
    Make,
    Markdown,
    Mc,
    Me,
    Mm,
    Mms,
    Mod,
    Mp,
    News,
    Nroff,
    Patch,
    Perl,
    Pl,
    Pm,
    Pp,
    Prg,
    ProgressCweb,
    ProgressPascal,
    Proto,
    Psf,
    R,
    Rc,
    Redif,
    Reg,
    Rul,
    Rules,
    Sa,
    Sc,
    Scd,
    Sgml,
    Sh,
    Sig,
    Sil,
    Smi,
    Sql,
    Src,
    Sys,
    Tcsh,
    Tex,
    Tf,
    Ttl,
    Txt,
    Typ,
    Uci,
    V,
    Vba,
    Web,
    Xfree86V3,
    Xfree86V4,
    Xml,
    Y,
    // 13 inline functions from filetype.lua
    InlineAsa,
    InlineBtm,
    InlineHook,
    InlineTcsh,
    InlineIn,
    InlinePrintcap,
    InlineTermcap,
    InlineModutils,
    InlineDocTxt,
    InlinePacmanLog,
    InlinePrintcapStar,
    InlineTermcapStar,
    InlineTilde,
}

fn ft_only(ft: impl Into<String>) -> Option<FiletypeMatch> {
    Some(FiletypeMatch {
        filetype: ft.into(),
        effects: Vec::new(),
        is_fallback: false,
    })
}

fn ft_with(ft: impl Into<String>, effects: Vec<BufferEffect>) -> Option<FiletypeMatch> {
    Some(FiletypeMatch {
        filetype: ft.into(),
        effects,
        is_fallback: false,
    })
}

fn getline(buf: Option<&dyn BufferLines>, lnum: isize) -> String {
    buf.and_then(|b| b.get_line(lnum)).unwrap_or_default()
}

fn getlines(buf: Option<&dyn BufferLines>, start: usize, end: Option<usize>) -> Vec<String> {
    buf.map(|b| b.get_lines(start, end)).unwrap_or_default()
}

fn nextnonblank(buf: Option<&dyn BufferLines>, start: usize) -> Option<(String, usize)> {
    let lines = getlines(buf, start, None);
    for (off, line) in lines.into_iter().enumerate() {
        if !line.trim().is_empty() {
            return Some((line, start + off));
        }
    }
    None
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn dirname(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) => "/",
        Some(idx) => &path[..idx],
        None => ".",
    }
}

fn strip_ext(name: &str) -> &str {
    match name.rfind('.') {
        Some(idx) if idx > 0 => &name[..idx],
        _ => name,
    }
}

fn global_str(host: &dyn FiletypeHost, name: &str) -> Option<String> {
    host.get_global(name).and_then(|v| v.into_string())
}

fn global_truthy(host: &dyn FiletypeHost, name: &str) -> bool {
    host.get_global(name).is_some_and(|v| v.is_truthy())
}

fn global_truthy_nonzero(host: &dyn FiletypeHost, name: &str) -> bool {
    match host.get_global(name) {
        Some(GlobalVal::Int(0)) | Some(GlobalVal::Bool(false)) | None => false,
        Some(_) => true,
    }
}

fn is_word_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Checks if `word` appears as a whole word (bounded by non-word chars) in `s`.
fn contains_word(s: &str, word: &str, ignore_case: bool) -> bool {
    let hay = if ignore_case {
        s.to_ascii_lowercase()
    } else {
        s.to_owned()
    };
    let needle = if ignore_case {
        word.to_ascii_lowercase()
    } else {
        word.to_owned()
    };
    let hb = hay.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return false;
    }
    let mut i = 0;
    while i + nb.len() <= hb.len() {
        if &hb[i..i + nb.len()] == nb {
            let left_ok = i == 0 || !is_word_char(hb[i - 1]);
            let right_ok = i + nb.len() == hb.len() || !is_word_char(hb[i + nb.len()]);
            if left_ok && right_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Checks if `s` starts with `word` followed by a word boundary (end or non-word char).
fn starts_with_word(s: &str, word: &str, ignore_case: bool) -> bool {
    let bytes = s.as_bytes();
    let word_bytes = word.as_bytes();
    let Some(prefix) = bytes.get(..word_bytes.len()) else {
        return false;
    };
    let eq = if ignore_case {
        prefix.eq_ignore_ascii_case(word_bytes)
    } else {
        prefix == word_bytes
    };
    if !eq {
        return false;
    }
    bytes
        .get(word_bytes.len())
        .is_none_or(|&b| !is_word_char(b))
}

/// Checks if `s` starts with any of `words` followed by a word boundary.
fn starts_with_any_word(s: &str, words: &[&str], ignore_case: bool) -> bool {
    words.iter().any(|w| starts_with_word(s, w, ignore_case))
}

/// Dispatches a built-in [`DetectFn`].
pub fn dispatch_detect(
    func: DetectFn,
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
    registry: &FiletypeRegistry,
) -> Option<FiletypeMatch> {
    match func {
        DetectFn::App => detect_app(path, buf, host),
        DetectFn::Asm => detect_asm(path, buf, host),
        DetectFn::Asp => detect_asp(buf, host),
        DetectFn::Bas => detect_bas(buf, host),
        DetectFn::Bash => detect_sh(path, &getlines(buf, 1, None), Some("bash"), host),
        DetectFn::Bindzone => detect_bindzone(buf),
        DetectFn::Cfg => detect_cfg(buf, host),
        DetectFn::Change => detect_change(buf),
        DetectFn::Changelog => detect_changelog(buf),
        DetectFn::Cl => detect_cl(buf),
        DetectFn::Class => detect_class(buf),
        DetectFn::Cls => detect_cls(buf, host),
        DetectFn::Cmd => detect_cmd(buf),
        DetectFn::Control => detect_control(buf),
        DetectFn::Copyright => detect_copyright(buf),
        DetectFn::Cpp => ft_only(if global_truthy(host, "cynlib_syntax_for_cpp") {
            "cynlib"
        } else {
            "cpp"
        }),
        DetectFn::Csh => detect_csh(path, buf, host),
        DetectFn::Dat => detect_dat(path, buf, host),
        DetectFn::Decl => detect_decl(buf),
        DetectFn::Def => detect_def(buf, host),
        DetectFn::Dep3patch => detect_dep3patch(path, buf),
        DetectFn::Dsp => detect_dsp(path, buf, host),
        DetectFn::Dtrace => detect_dtrace(buf, host),
        DetectFn::E => detect_e(buf, host),
        DetectFn::Edn => detect_edn(buf),
        DetectFn::Ent => detect_ent(buf),
        DetectFn::Euphoria => {
            ft_only(global_str(host, "filetype_euphoria").unwrap_or_else(|| "euphoria3".to_owned()))
        }
        DetectFn::Ex => detect_ex(buf, host),
        DetectFn::F => detect_f(buf, host),
        DetectFn::Foam => detect_foam(buf),
        DetectFn::Frm => detect_frm(buf, host),
        DetectFn::Fs => detect_fs(buf, host),
        DetectFn::FvwmV1 => ft_with(
            "fvwm",
            vec![BufferEffect::SetBufVar {
                name: "fvwm_version".to_owned(),
                value: GlobalVal::Int(1),
            }],
        ),
        DetectFn::FvwmV2 => ft_with(
            "fvwm",
            vec![BufferEffect::SetBufVar {
                name: "fvwm_version".to_owned(),
                value: GlobalVal::Int(2),
            }],
        ),
        DetectFn::Git => detect_git(buf),
        DetectFn::Haredoc => detect_haredoc(path, host),
        DetectFn::Header => detect_header(buf, host),
        DetectFn::Html => detect_html(buf),
        DetectFn::Hw => {
            if getline(buf, 1).to_ascii_lowercase().contains("<?php") {
                ft_only("php")
            } else {
                ft_only("virata")
            }
        }
        DetectFn::I => detect_i(path, buf, host),
        DetectFn::Idl => detect_idl(buf),
        DetectFn::Inc => detect_inc(path, buf, host),
        DetectFn::Inp => detect_inp(buf),
        DetectFn::Install => {
            if getline(buf, 1).to_ascii_lowercase().contains("<?php") {
                ft_only("php")
            } else {
                detect_sh(path, &getlines(buf, 1, None), Some("bash"), host)
            }
        }
        DetectFn::Int => {
            if let Some(ft) = global_str(host, "filetype_int") {
                ft_only(ft)
            } else if is_objectscript_routine(buf) {
                ft_only("objectscript_routine")
            } else {
                ft_only("hex")
            }
        }
        DetectFn::Ksh => detect_sh(path, &getlines(buf, 1, None), Some("ksh"), host),
        DetectFn::Ll => detect_ll(buf),
        DetectFn::Log => detect_log(path),
        DetectFn::Lpc => detect_lpc(buf, host),
        DetectFn::Lsl => detect_lsl(buf, host),
        DetectFn::M => detect_m(buf, host),
        DetectFn::M4 => detect_m4(path, buf, host),
        DetectFn::Mac => {
            if let Some(ft) = global_str(host, "filetype_mac") {
                ft_only(ft)
            } else if is_objectscript_routine(buf) {
                ft_only("objectscript_routine")
            } else {
                detect_asm(path, buf, host)
            }
        }
        DetectFn::Make => detect_make(path, buf, host),
        DetectFn::Markdown => {
            ft_only(global_str(host, "filetype_md").unwrap_or_else(|| "markdown".to_owned()))
        }
        DetectFn::Mc => detect_mc(buf),
        DetectFn::Me => {
            let f = basename(path).to_ascii_lowercase();
            if f != "read.me" && f != "click.me" {
                ft_only("nroff")
            } else {
                None
            }
        }
        DetectFn::Mm => detect_mm(buf),
        DetectFn::Mms => detect_mms(buf),
        DetectFn::Mod => detect_mod(path, buf, host),
        DetectFn::Mp => ft_with(
            "mp",
            vec![BufferEffect::SetBufVar {
                name: "mp_metafun".to_owned(),
                value: GlobalVal::Int(1),
            }],
        ),
        DetectFn::News => {
            if getline(buf, 1).to_ascii_lowercase().contains("; urgency=") {
                ft_only("debchangelog")
            } else {
                None
            }
        }
        DetectFn::Nroff => detect_nroff(buf),
        DetectFn::Patch => detect_patch(buf),
        DetectFn::Perl => detect_perl(path, buf),
        DetectFn::Pl => detect_pl(buf, host),
        DetectFn::Pm => {
            let line = getline(buf, 1);
            if line.contains("XPM2") {
                ft_only("xpm2")
            } else if line.contains("XPM") {
                ft_only("xpm")
            } else {
                ft_only("perl")
            }
        }
        DetectFn::Pp => detect_pp(buf, host),
        DetectFn::Prg => {
            if let Some(ft) = global_str(host, "filetype_prg") {
                ft_only(ft)
            } else if is_rapid(buf, None) {
                ft_only("rapid")
            } else {
                ft_only("clipper")
            }
        }
        DetectFn::ProgressCweb => {
            if let Some(ft) = global_str(host, "filetype_w") {
                ft_only(ft)
            } else if getline(buf, 1).to_ascii_lowercase().starts_with("&analyze")
                || getline(buf, 3)
                    .to_ascii_lowercase()
                    .starts_with("&global-define")
            {
                ft_only("progress")
            } else {
                ft_only("cweb")
            }
        }
        DetectFn::ProgressPascal => detect_progress_pascal(buf, host),
        DetectFn::Proto => detect_proto(buf),
        DetectFn::Psf => detect_psf(buf),
        DetectFn::R => detect_r(buf, host),
        DetectFn::Rc => {
            if !path.contains("/etc/Muttrc.d/") {
                ft_only("rc")
            } else {
                None
            }
        }
        DetectFn::Redif => {
            for line in getlines(buf, 1, Some(5)) {
                if line.to_ascii_lowercase().starts_with("template-type:") {
                    return ft_only("redif");
                }
            }
            None
        }
        DetectFn::Reg => {
            let line = getline(buf, 1).to_ascii_lowercase();
            if find(&line, "^regedit[0-9]*%s*$").is_some()
                || find(&line, "^windows registry editor version %d*%.%d*%s*$").is_some()
            {
                ft_only("registry")
            } else {
                None
            }
        }
        DetectFn::Rul => {
            let joined = getlines(buf, 1, Some(6)).join("").to_ascii_lowercase();
            if joined.contains("installshield") {
                ft_only("ishd")
            } else {
                ft_only("diva")
            }
        }
        DetectFn::Rules => detect_rules(path, host),
        DetectFn::Sa => {
            let joined = getlines(buf, 1, Some(4)).join("\n");
            if joined.starts_with(';') || joined.contains("\n;") {
                ft_only("tiasm")
            } else {
                ft_only("sather")
            }
        }
        DetectFn::Sc => detect_sc(buf),
        DetectFn::Scd => detect_scd(buf),
        DetectFn::Sgml => detect_sgml(buf),
        DetectFn::Sh => detect_sh(path, &getlines(buf, 1, None), None, host),
        DetectFn::Sig => detect_sig(buf, host),
        DetectFn::Sil => detect_sil(buf),
        DetectFn::Smi => {
            if contains_word(&getline(buf, 1), "smil", true) {
                ft_only("smil")
            } else {
                ft_only("mib")
            }
        }
        DetectFn::Sql => {
            ft_only(global_str(host, "filetype_sql").unwrap_or_else(|| "sql".to_owned()))
        }
        DetectFn::Src => detect_src(buf, host),
        DetectFn::Sys => {
            if let Some(ft) = global_str(host, "filetype_sys") {
                ft_only(ft)
            } else if is_rapid(buf, None) {
                ft_only("rapid")
            } else {
                ft_only("bat")
            }
        }
        DetectFn::Tcsh => detect_sh(path, &getlines(buf, 1, None), Some("tcsh"), host),
        DetectFn::Tex => detect_tex(path, buf, host),
        DetectFn::Tf => {
            for line in getlines(buf, 1, None) {
                let t = line.trim_start();
                if !t.is_empty() && !t.starts_with(';') && !t.starts_with('/') {
                    return ft_only("terraform");
                }
            }
            ft_only("tf")
        }
        DetectFn::Ttl => {
            let line = getline(buf, 1).to_ascii_lowercase();
            if find(&line, "^@?prefix").is_some() || find(&line, "^@?base").is_some() {
                ft_only("turtle")
            } else {
                ft_only("teraterm")
            }
        }
        DetectFn::Txt => {
            if find(&getline(buf, -1), "vim:.*ft=help").is_none() {
                ft_only("text")
            } else {
                None
            }
        }
        DetectFn::Typ => detect_typ(buf, host),
        DetectFn::Uci => detect_uci(buf),
        DetectFn::V => detect_v(buf, host),
        DetectFn::Vba => {
            let line = getline(buf, 1);
            if find(&line, "^[\"#] Vimball Archiver").is_some() {
                ft_only("vim")
            } else {
                ft_only("vb")
            }
        }
        DetectFn::Web => {
            for line in getlines(buf, 1, Some(5)) {
                if line.starts_with('%') {
                    return ft_only("web");
                }
            }
            ft_only("winbatch")
        }
        DetectFn::Xfree86V3 => {
            let mut effects = Vec::new();
            if contains_word(&getline(buf, 1), "XConfigurator", false) {
                effects.push(BufferEffect::SetBufVar {
                    name: "xf86conf_xfree86_version".to_owned(),
                    value: GlobalVal::Int(3),
                });
            }
            ft_with("xf86conf", effects)
        }
        DetectFn::Xfree86V4 => ft_with(
            "xf86conf",
            vec![BufferEffect::SetBufVar {
                name: "xf86conf_xfree86_version".to_owned(),
                value: GlobalVal::Int(4),
            }],
        ),
        DetectFn::Xml => detect_xml(buf),
        DetectFn::Y => detect_y(buf),

        // ---- 13 inline functions from filetype.lua ----
        DetectFn::InlineAsa => {
            ft_only(global_str(host, "filetype_asa").unwrap_or_else(|| "aspvbs".to_owned()))
        }
        DetectFn::InlineBtm => {
            if global_truthy_nonzero(host, "dosbatch_syntax_for_btm") {
                ft_only("dosbatch")
            } else {
                ft_only("btm")
            }
        }
        DetectFn::InlineHook => {
            if getline(buf, 1) == "[Trigger]" {
                ft_only("confini")
            } else {
                None
            }
        }
        DetectFn::InlineTcsh => detect_shell(path, &getlines(buf, 1, None), Some("tcsh"), host),
        DetectFn::InlineIn => {
            if basename(path) != "configure.in" {
                detect_noext(path, buf, host, registry)
            } else {
                None
            }
        }
        DetectFn::InlinePrintcap => ft_with(
            "ptcap",
            vec![BufferEffect::SetBufVar {
                name: "ptcap_type".to_owned(),
                value: GlobalVal::Str("print".to_owned()),
            }],
        ),
        DetectFn::InlineTermcap => ft_with(
            "ptcap",
            vec![BufferEffect::SetBufVar {
                name: "ptcap_type".to_owned(),
                value: GlobalVal::Str("term".to_owned()),
            }],
        ),
        DetectFn::InlineModutils => {
            if !host.is_executable(path) {
                ft_only("modconf")
            } else {
                None
            }
        }
        DetectFn::InlineDocTxt => detect_inline_doc_txt(buf),
        DetectFn::InlinePacmanLog => {
            if host.fs_stat_exists(path) {
                ft_only("pacmanlog")
            } else {
                None
            }
        }
        DetectFn::InlinePrintcapStar => detect_printcap("print", host),
        DetectFn::InlineTermcapStar => detect_printcap("term", host),
        DetectFn::InlineTilde => {
            let short = path.trim_end_matches('~');
            if short != path && !short.is_empty() {
                registry.match_filetype(Some(short), buf, host)
            } else {
                None
            }
        }
    }
}

/// Strips the last `.ext` from `path` and recursively re-runs filetype matching.
pub fn detect_noext(
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
    registry: &FiletypeRegistry,
) -> Option<FiletypeMatch> {
    let tail_start = path.rfind('/').map(|i| i + 1).unwrap_or(0);
    let dot_rel = path[tail_start..].rfind('.')?;
    if dot_rel == 0 {
        return None;
    }
    let root = &path[..tail_start + dot_rel];
    if root == path {
        return None;
    }
    registry.match_filetype(Some(root), buf, host)
}

fn detect_inline_doc_txt(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let line = getline(buf, -1);
    const HELP_MODELINES: &[&str] = &[
        "^vim:ft=help[:%s]",
        "^vim:ft=help$",
        "^vim:filetype=help[:%s]",
        "^vim:filetype=help$",
        "^vim:.*[:%s]ft=help[:%s]",
        "^vim:.*[:%s]ft=help$",
        "^vim:.*[:%s]filetype=help[:%s]",
        "^vim:.*[:%s]filetype=help$",
        "%svim:ft=help[:%s]",
        "%svim:ft=help$",
        "%svim:filetype=help[:%s]",
        "%svim:filetype=help$",
        "%svim:.*[:%s]ft=help[:%s]",
        "%svim:.*[:%s]ft=help$",
        "%svim:.*[:%s]filetype=help[:%s]",
        "%svim:.*[:%s]filetype=help$",
    ];
    if find_any(&line, HELP_MODELINES) {
        ft_only("help")
    } else {
        None
    }
}

fn detect_app(
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_app") {
        return ft_only(ft);
    }
    for (idx, line) in getlines(buf, 1, Some(100)).into_iter().enumerate() {
        let lnum = idx + 1;
        if !find_any(&line, &["^%s*%%", "^%s*$"]) {
            if find(&line, "^%s*{").is_some() {
                let tail = basename(path);
                let name = strip_ext(strip_ext(tail));
                let joined = getlines(buf, lnum, Some(lnum + 9))
                    .into_iter()
                    .filter(|v| find(v, "^%s*%%").is_none())
                    .collect::<Vec<_>>()
                    .join(" ");
                let escaped = lua_pat::pesc(name);
                let p1 = format!("^%s*{{%s*application%s*,%s*'{escaped}'%s*,");
                let p2 = format!("^%s*{{%s*application%s*,%s*{escaped}%s*,");
                if find(&joined, &p1).is_some() || find(&joined, &p2).is_some() {
                    return ft_only("erlang");
                }
            }
            return None;
        }
    }
    None
}

fn is_objectscript_routine(buf: Option<&dyn BufferLines>) -> bool {
    let line1 = getline(buf, 1);
    let line1 = line1.strip_prefix('\u{feff}').unwrap_or(&line1);
    let trimmed = line1.trim_start();
    if !starts_with_word(trimmed, "routine", true) {
        return false;
    }
    let after = &trimmed["routine".len()..];
    if !after.starts_with(|c: char| c.is_ascii_whitespace()) {
        return false;
    }
    let rest = after.trim_start();
    let mut chars = rest.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first == '%' || first.is_ascii_alphabetic()) {
        return false;
    }
    let mut end = first.len_utf8();
    for ch in chars {
        if ch == '%' || ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
            end += ch.len_utf8();
        } else {
            break;
        }
    }
    let tail = rest[end..].trim_start();
    tail.is_empty() || tail.starts_with('[') || tail.starts_with(';')
}

fn detect_asm_syntax(buf: Option<&dyn BufferLines>) -> Option<String> {
    let lines = format!(
        " {} ",
        getlines(buf, 1, Some(5)).join(" ").to_ascii_lowercase()
    );
    if let Some(m) = match_first(&lines, "%sasmsyntax=([a-zA-Z0-9]+)%s") {
        return Some(m);
    }
    let mut is_slash_star = false;
    for line in getlines(buf, 1, Some(50)) {
        if line.starts_with("/*") {
            is_slash_star = true;
        }
        let lower = line.to_ascii_lowercase();
        let trimmed = lower.trim_start();
        let is_masm_seg = ["const", "_bss", "_data", "_text"].iter().any(|seg| {
            lower.strip_prefix(seg).is_some_and(|rest| {
                rest.starts_with(|c: char| c.is_ascii_whitespace())
                    && starts_with_word(rest.trim_start(), "segment", false)
            })
        });
        let is_masm_dot = find(trimmed, "^%.[2-6]86p?")
            .is_some_and(|(_, e)| trimmed.as_bytes().get(e).is_none_or(|&b| !is_word_char(b)))
            || starts_with_word(trimmed, ".xmm", false);
        if line.starts_with("; Listing generated by Microsoft") || is_masm_seg || is_masm_dot {
            return Some("masm".to_owned());
        }
        if line.contains("Texas Instruments Incorporated")
            || (line.starts_with('*') && !is_slash_star)
        {
            return Some("tiasm".to_owned());
        }
        for kw in [".title", ".ident", ".macro", ".subtitle", ".library"] {
            if let Some(idx) = lower.find(kw) {
                let end = idx + kw.len();
                if lower.as_bytes().get(end).is_none_or(|&b| !is_word_char(b)) {
                    return Some("vmasm".to_owned());
                }
            }
        }
    }
    None
}

fn detect_asm(
    _path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    let mut syntax = host
        .get_buf_var("asmsyntax")
        .and_then(|v| v.into_string())
        .filter(|s| !s.is_empty());
    if syntax.is_none() {
        syntax = detect_asm_syntax(buf);
    }
    let syntax = match syntax {
        Some(s) if !s.is_empty() => s,
        _ => match host.get_global("asmsyntax") {
            Some(GlobalVal::Str(s)) if !s.is_empty() => s,
            _ => "asm".to_owned(),
        },
    };
    ft_with(
        syntax.clone(),
        vec![BufferEffect::SetBufVar {
            name: "asmsyntax".to_owned(),
            value: GlobalVal::Str(syntax),
        }],
    )
}

fn detect_asp(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_asp") {
        return ft_only(ft);
    }
    if getlines(buf, 1, Some(3))
        .join("")
        .to_ascii_lowercase()
        .contains("perlscript")
    {
        return ft_only("aspperl");
    }
    ft_only("aspvbs")
}

fn is_visual_basic_content(line: &str) -> bool {
    let t = line.trim_start().to_ascii_lowercase();
    if let Some(rest) = t.strip_prefix("attribute")
        && rest.starts_with(|c: char| c.is_ascii_whitespace())
        && rest.trim_start().starts_with("vb_name")
    {
        return true;
    }
    if let Some(rest) = t.strip_prefix("begin")
        && rest.starts_with(|c: char| c.is_ascii_whitespace())
    {
        let after = rest.trim_start();
        if after.starts_with("vb.") || find(after, "^{[%x%-]+}").is_some() && after.contains('-') {
            return true;
        }
    }
    false
}

fn detect_bas(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_bas") {
        return ft_only(ft);
    }
    const FB_KEYWORDS: &[&str] = &[
        "extern",
        "var",
        "enum",
        "private",
        "scope",
        "union",
        "byref",
        "operator",
        "constructor",
        "delete",
        "namespace",
        "public",
        "property",
        "with",
        "destructor",
        "using",
    ];
    const FB_OPTIONS: &[&str] = &[
        "byval",
        "dynamic",
        "escape",
        "gosub",
        "nogosub",
        "nokeyword",
        "private",
        "static",
    ];
    const FB_DEF: &[&str] = &[
        "defbyte",
        "deflongint",
        "defshort",
        "defubyte",
        "defuint",
        "defulongint",
        "defushort",
    ];

    for line in getlines(buf, 1, Some(100)) {
        if is_visual_basic_content(&line) {
            return ft_only("vb");
        }
        let t = line.trim_start();
        let tl = t.to_ascii_lowercase();
        let is_fb_comment = t.starts_with("/'");
        let is_fb_preproc = find(&tl, "^#%s*%a+").is_some()
            || (tl.starts_with("option")
                && tl["option".len()..].starts_with(|c: char| c.is_ascii_whitespace())
                && starts_with_any_word(tl["option".len()..].trim_start(), FB_OPTIONS, false))
            || ((tl.starts_with("''") || tl.starts_with("rem"))
                && starts_with_word(
                    tl[if tl.starts_with("''") { 2 } else { 3 }..].trim_start(),
                    "$lang",
                    false,
                ))
            || starts_with_any_word(&tl, FB_DEF, false);
        let is_fb_kw = FB_KEYWORDS.iter().any(|kw| {
            starts_with_word(&tl, kw, false)
                && !tl[kw.len()..].trim_start().starts_with([':', '=', '('])
        });
        if is_fb_comment || is_fb_preproc || is_fb_kw {
            return ft_only("freebasic");
        }
        let is_qb64 = find(&tl, "^%$%a+").is_some()
            || (tl.starts_with("option")
                && tl["option".len()..].starts_with(|c: char| c.is_ascii_whitespace())
                && starts_with_any_word(
                    tl["option".len()..].trim_start(),
                    &["_explicit", "explicitarray", "_explicitarray"],
                    false,
                ));
        if is_qb64 {
            return ft_only("qb64");
        }
    }
    ft_only("basic")
}

fn detect_bindzone(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let lines = getlines(buf, 1, Some(4)).join("");
    if find_any(
        &lines,
        &[
            "^; <<>> DiG [0-9%.]+.* <<>>",
            "%$ORIGIN",
            "%$TTL",
            "IN%s+SOA",
        ],
    ) {
        ft_only("bindzone")
    } else {
        None
    }
}

fn is_rapid(buf: Option<&dyn BufferLines>, ext: Option<&str>) -> bool {
    if ext == Some("cfg") {
        let line = getline(buf, 1).to_ascii_lowercase();
        return find_any(
            &line,
            &[
                "eio:cfg", "mmc:cfg", "moc:cfg", "proc:cfg", "sio:cfg", "sys:cfg",
            ],
        );
    }
    if let Some((line, _)) = nextnonblank(buf, 1) {
        let tl = line.trim_start().to_ascii_lowercase();
        if tl.starts_with("%%%") {
            return true;
        }
        if let Some(rest) = tl.strip_prefix("module")
            && rest.starts_with(|c: char| c.is_ascii_whitespace())
        {
            let after = rest.trim_start();
            let end = after.bytes().take_while(|&b| is_word_char(b)).count();
            if end > 0 {
                let tail = after[end..].trim_start();
                return tail.is_empty() || tail.starts_with('(');
            }
        }
    }
    false
}

fn detect_cfg(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_cfg") {
        return ft_only(ft);
    }
    if is_rapid(buf, Some("cfg")) {
        return ft_only("rapid");
    }
    ft_only("cfg")
}

fn detect_change(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let first = getline(buf, 1);
    if first.starts_with('#') || first.starts_with('!') {
        return ft_only("ch");
    }
    for line in getlines(buf, 1, Some(10)) {
        if line.starts_with('@') {
            return ft_only("change");
        }
        if line.contains("MODULE") {
            return ft_only("chill");
        }
        let lower = line.to_ascii_lowercase();
        if find_any(&lower, &["main%s*%(", "#%s*include", "//"]) {
            return ft_only("ch");
        }
    }
    ft_only("chill")
}

fn detect_changelog(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    if getline(buf, 1).to_ascii_lowercase().contains("; urgency=") {
        ft_only("debchangelog")
    } else {
        ft_only("changelog")
    }
}

fn detect_cl(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    if getlines(buf, 1, Some(4)).join("").contains("/*") {
        ft_only("opencl")
    } else {
        ft_only("lisp")
    }
}

fn detect_class(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let line = getline(buf, 1);
    // Java class magic bytes: 0xCA 0xFE 0xBA 0xBE
    if !line.as_bytes().starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]) {
        ft_only("stata")
    } else {
        None
    }
}

fn detect_cls(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_cls") {
        return ft_only(ft);
    }
    let line1 = getline(buf, 1);
    if line1.starts_with("#!")
        && (contains_word(&line1, "rexx", false) || contains_word(&line1, "regina", false))
    {
        return ft_only("rexx");
    }
    if line1 == "VERSION 1.0 CLASS" {
        return ft_only("vb");
    }

    let mut cur = nextnonblank(buf, 1);
    let mut nonblank1: Option<String> = None;
    while let Some((line, lnum)) = cur {
        let t = line.trim_start();
        if starts_with_any_word(t, &["import", "include", "includegenerator"], true) {
            cur = nextnonblank(buf, lnum + 1);
        } else {
            nonblank1 = Some(line);
            break;
        }
    }

    if let Some(ref nb) = nonblank1 {
        let t = nb.trim_start();
        if starts_with_word(t, "class", true) {
            let after = &t["class".len()..];
            if after.starts_with(|c: char| c.is_ascii_whitespace()) {
                let rest = after.trim_start();
                let mut chars = rest.chars();
                if let Some(first) = chars.next()
                    && (first == '%' || first.is_ascii_alphabetic())
                {
                    let mut end = first.len_utf8();
                    for ch in chars {
                        if ch == '%' || ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
                            end += ch.len_utf8();
                        } else {
                            break;
                        }
                    }
                    let tail = &rest[end..];
                    let tail_trimmed = tail.trim_start();
                    if tail_trimmed.is_empty()
                        || tail_trimmed.starts_with('[')
                        || tail_trimmed.starts_with('{')
                        || (tail.starts_with(|c: char| c.is_ascii_whitespace())
                            && starts_with_word(tail_trimmed, "extends", true))
                    {
                        return ft_only("objectscript");
                    }
                }
            }
        }
        if nb.starts_with('%') || nb.starts_with('\\') {
            return ft_only("tex");
        }
        if find_any(nb, &["^%s*/%*", "^%s*::%w"]) {
            return ft_only("rexx");
        }
    }
    ft_only("st")
}

fn detect_cmd(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let lines = getlines(buf, 1, Some(20));
    let joined = lines.join("\n");
    let is_lnk = joined.contains("MEMORY")
        || joined.contains("SECTIONS")
        || lines.iter().any(|l| {
            (l.starts_with("--")
                && l.as_bytes()
                    .get(2)
                    .is_some_and(|b| !b.is_ascii_whitespace()))
                || l.starts_with("//")
        });
    if is_lnk {
        return ft_only("lnk");
    }
    if getline(buf, 1).starts_with("/*") {
        ft_only("rexx")
    } else {
        ft_only("dosbatch")
    }
}

/// Generic configuration file fallback (`detect.conf`).
pub fn detect_conf(
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    if host.did_filetype() {
        return None;
    }
    if let Some(ignore_pat) = global_str(host, "ft_ignore_pat")
        && find(path, &ignore_pat).is_some()
    {
        return None;
    }
    if path.ends_with(".conf") {
        return ft_only("conf");
    }
    for line in getlines(buf, 1, Some(5)) {
        if line.starts_with('#') {
            return ft_only("conf");
        }
    }
    None
}

fn detect_control(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let line1 = getline(buf, 1);
    if line1.starts_with("Source:") || line1.starts_with("Package:") {
        ft_only("debcontrol")
    } else if line1.starts_with("Tests:") || line1.starts_with("Test-Command:") {
        ft_only("autopkgtest")
    } else {
        None
    }
}

fn detect_copyright(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    if getline(buf, 1).starts_with("Format:") {
        ft_only("debcopyright")
    } else {
        None
    }
}

fn detect_csh(
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    if host.did_filetype() {
        return None;
    }
    let contents = getlines(buf, 1, None);
    if let Some(ft) = global_str(host, "filetype_csh") {
        detect_shell(path, &contents, Some(&ft), host)
    } else if host.shell_option().contains("tcsh") {
        detect_shell(path, &contents, Some("tcsh"), host)
    } else {
        detect_shell(path, &contents, Some("csh"), host)
    }
}

fn detect_dat(
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    let fname = basename(path).to_ascii_lowercase();
    if find_any(
        &fname,
        &[
            "^upstream%.dat$",
            "^upstream%..*%.dat$",
            "^.*%.upstream%.dat$",
        ],
    ) {
        return ft_only("upstreamdat");
    }
    if let Some(ft) = global_str(host, "filetype_dat") {
        return ft_only(ft);
    }
    if let Some((line, _)) = nextnonblank(buf, 1) {
        let t = line.trim_start();
        if find(t, "^&%w+").is_some() || starts_with_word(t, "defdat", true) {
            return ft_only("krl");
        }
    }
    None
}

fn detect_decl(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(3)) {
        if line.to_ascii_lowercase().starts_with("<!sgml") {
            return ft_only("sgmldecl");
        }
    }
    None
}

fn detect_dep3patch(path: &str, buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    if basename(path) == "series" {
        return None;
    }
    const HEADERS: &[&str] = &[
        "Description:",
        "Subject:",
        "Origin:",
        "Bug:",
        "Forwarded:",
        "Author:",
        "From:",
        "Reviewed-by:",
        "Acked-by:",
        "Last-Updated:",
        "Applied-Upstream:",
    ];
    for line in getlines(buf, 1, Some(100)) {
        if HEADERS.iter().any(|h| line.starts_with(h)) {
            return ft_only("dep3patch");
        }
        if line.starts_with("---") {
            return None;
        }
    }
    None
}

fn detect_dtrace(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if host.did_filetype() {
        return None;
    }
    for line in getlines(buf, 1, Some(100)) {
        if starts_with_any_word(&line, &["module", "import"], true) {
            return ft_only("d");
        }
        if find_any(
            &line,
            &["^#!%S+dtrace", "#pragma%s+D%s+option", ":%S-:%S-:"],
        ) {
            return ft_only("dtrace");
        }
    }
    ft_only("d")
}

fn is_modula2(buf: Option<&dyn BufferLines>) -> bool {
    let Some((line, _)) = nextnonblank(buf, 1) else {
        return false;
    };
    if line.trim_start().starts_with("(*") {
        return true;
    }
    // `\<MODULE\s\+\w\+\s*\%(\[.*]\s*\)\=;`
    if let Some(idx) = line.find("MODULE") {
        let left_ok = idx == 0 || !is_word_char(line.as_bytes()[idx - 1]);
        if left_ok {
            let after = &line[idx + "MODULE".len()..];
            if after.starts_with(|c: char| c.is_ascii_whitespace()) {
                let ident = after.trim_start();
                let wlen = ident.bytes().take_while(|&b| is_word_char(b)).count();
                if wlen > 0 {
                    let rest = ident[wlen..].trim_start();
                    if rest.starts_with(';') {
                        return true;
                    }
                    if let Some(after_bracket) = rest.strip_prefix('[')
                        && let Some(close) = after_bracket.find(']')
                        && after_bracket[close + 1..].trim_start().starts_with(';')
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn modula2_match(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    let mut dialect =
        global_str(host, "modula2_default_dialect").unwrap_or_else(|| "pim".to_owned());
    let mut extension = global_str(host, "modula2_default_extension").unwrap_or_default();

    for line in getlines(buf, 1, Some(200)) {
        if let Some((_, _, caps)) = lua_pat::find_captures(&line, "%(%*!m2(%w+)%+(%w+)%*%)") {
            if let Some(d) = caps.first()
                && matches!(d.as_str(), "iso" | "pim" | "r10")
            {
                dialect = d.clone();
            }
            if let Some(e) = caps.get(1)
                && e == "gm2"
            {
                extension = e.clone();
            }
            break;
        }
        if let Some(d) = match_first(&line, "%(%*!m2(%w+)%*%)") {
            if matches!(d.as_str(), "iso" | "pim" | "r10") {
                dialect = d;
            }
            break;
        }
    }

    ft_with(
        "modula2",
        vec![BufferEffect::CallModula2SetDialect { dialect, extension }],
    )
}

fn detect_def(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if getline(buf, 1).contains("%%") {
        return ft_only("tex");
    }
    if global_str(host, "filetype_def").as_deref() == Some("modula2") || is_modula2(buf) {
        return modula2_match(buf, host);
    }
    if let Some(ft) = global_str(host, "filetype_def") {
        return ft_only(ft);
    }
    ft_only("def")
}

fn detect_dsp(
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_dsp") {
        return ft_only(ft);
    }
    let fname = basename(path);
    if find(fname, "^[mM]akefile.*$").is_some() {
        return ft_only("make");
    }
    for line in getlines(buf, 1, Some(200)) {
        if find_any(
            &line,
            &[
                "#.*",
                "^.*Microsoft Developer Studio Project File.*$",
                "^!MESSAGE This is not a valid makefile\\..+$",
                "^!(IF,ELSEIF,ENDIF).*$",
                "^SOURCE=.*$",
            ],
        ) {
            return ft_only("make");
        }
    }
    ft_only("faust")
}

fn detect_e(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_euphoria") {
        return ft_only(ft);
    }
    for line in getlines(buf, 1, Some(100)) {
        if find_any(&line, &["^%s*<'%s*$", "^%s*'>%s*$"]) {
            return ft_only("specman");
        }
    }
    ft_only("eiffel")
}

fn detect_edn(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let line = getline(buf, 1);
    let t = line.trim_start();
    if let Some(after) = t.strip_prefix('(')
        && starts_with_word(after.trim_start(), "edif", true)
    {
        return ft_only("edif");
    }
    ft_only("clojure")
}

fn detect_ent(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(5)) {
        let t = line.trim_start();
        if t.starts_with('#') || t.starts_with('{') {
            return ft_only("cl");
        }
        if !t.is_empty() {
            break;
        }
    }
    ft_only("dtd")
}

fn detect_ex(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_euphoria") {
        return ft_only(ft);
    }
    for line in getlines(buf, 1, Some(100)) {
        if line.starts_with("--") || starts_with_any_word(&line, &["ifdef", "include"], true) {
            return ft_only("euphoria3");
        }
    }
    ft_only("elixir")
}

fn is_forth(buf: Option<&dyn BufferLines>) -> bool {
    if let Some((first, _)) = nextnonblank(buf, 1) {
        let fl = first.to_ascii_lowercase();
        if find_any(&fl, &["^%{%s", "^%{$", "^optional%s"]) {
            return true;
        }
    }
    for line in getlines(buf, 1, Some(100)) {
        if find(&line, "^[:(\\] ").is_some() {
            return true;
        }
    }
    false
}

fn detect_f(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_f") {
        return ft_only(ft);
    }
    if is_forth(buf) {
        ft_only("forth")
    } else {
        ft_only("fortran")
    }
}

fn detect_foam(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let mut foam_file = false;
    for line in getlines(buf, 1, Some(15)) {
        if line.starts_with("FoamFile") {
            foam_file = true;
        } else if foam_file && line.trim_start().starts_with("object") {
            return ft_only("foam");
        }
    }
    None
}

fn detect_frm(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_frm") {
        return ft_only(ft);
    }
    if getline(buf, 1) == "VERSION 5.00" {
        return ft_only("vb");
    }
    for line in getlines(buf, 1, Some(5)) {
        if is_visual_basic_content(&line) {
            return ft_only("vb");
        }
    }
    ft_only("form")
}

fn detect_fs(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_fs") {
        return ft_only(ft);
    }
    if is_forth(buf) {
        ft_only("forth")
    } else {
        ft_only("fsharp")
    }
}

fn detect_git(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let line = getline(buf, 1);
    if line.starts_with("ref: ") {
        return ft_only("git");
    }
    let hex_len = line.bytes().take_while(|b| b.is_ascii_hexdigit()).count();
    if hex_len >= 40
        && line
            .as_bytes()
            .get(hex_len)
            .is_none_or(|&b| !is_word_char(b))
    {
        return ft_only("git");
    }
    None
}

fn detect_haredoc(path: &str, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if global_truthy(host, "filetype_haredoc") {
        let depth = host
            .get_global("haredoc_search_depth")
            .and_then(|v| v.as_int())
            .unwrap_or(1)
            .max(0) as usize;
        if host.dir_has_extension(dirname(path), ".ha", depth + 1) {
            return ft_only("haredoc");
        }
    }
    None
}

fn detect_header(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(200)) {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("@interface")
            || lower.starts_with("@end")
            || lower.starts_with("@class")
        {
            return ft_only(if global_truthy(host, "c_syntax_for_h") {
                "objc"
            } else {
                "objcpp"
            });
        }
    }
    if global_truthy(host, "c_syntax_for_h") {
        ft_only("c")
    } else if global_truthy(host, "ch_syntax_for_h") {
        ft_only("ch")
    } else {
        ft_only("cpp")
    }
}

fn detect_html(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    const DJANGO_TAGS: &[&str] = &[
        "autoescape",
        "block",
        "comment",
        "csrf_token",
        "cycle",
        "debug",
        "extends",
        "filter",
        "firstof",
        "for",
        "if",
        "ifchanged",
        "include",
        "load",
        "lorem",
        "now",
        "query_string",
        "regroup",
        "resetcycle",
        "spaceless",
        "templatetag",
        "url",
        "verbatim",
        "widthratio",
        "with",
    ];
    for line in getlines(buf, 1, Some(40)) {
        if line.contains("@if")
            || line.contains("@for")
            || line.contains("@defer")
            || line.contains("@switch")
            || line.contains("*ngIf")
            || line.contains("*ngFor")
            || line.contains("*ngSwitch")
            || line.contains("*ngTemplateOutlet")
            || contains_word(&line, "ng-template", false)
            || contains_word(&line, "ng-content", false)
        {
            return ft_only("htmlangular");
        }
        if contains_word(&line, "DTD", false) && find(&line, "DTD%s+XHTML%s").is_some() {
            return ft_only("xhtml");
        }
        if find(&line, "{#%s+").is_some() {
            return ft_only("htmldjango");
        }
        if let Some(idx) = line.find("{%") {
            let after = line[idx + 2..].trim_start();
            if starts_with_any_word(after, DJANGO_TAGS, true) {
                return ft_only("htmldjango");
            }
        }
        if line.contains("<extend") || line.contains("<super>") {
            return ft_only("superhtml");
        }
    }
    ft_only("html")
}

fn detect_i(
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_i") {
        return ft_only(ft);
    }
    const SWIG_KEYWORDS: &[&str] = &[
        "%addmethods",
        "%apply",
        "%beginfile",
        "%clear",
        "%constant",
        "%define",
        "%echo",
        "%enddef",
        "%endoffile",
        "%extend",
        "%feature",
        "%fragment",
        "%ignore",
        "%import",
        "%importfile",
        "%include",
        "%includefile",
        "%inline",
        "%insert",
        "%keyword",
        "%module",
        "%name",
        "%namewarn",
        "%native",
        "%newobject",
        "%parms",
        "%pragma",
        "%rename",
        "%template",
        "%typedef",
        "%typemap",
        "%types",
        "%varargs",
        "%warn",
    ];
    for line in getlines(buf, 1, Some(50)) {
        let t = line.trim_start();
        if t.starts_with(';') || line.starts_with('*') {
            return detect_asm(path, buf, host);
        }
        if t.starts_with("%{") || SWIG_KEYWORDS.iter().any(|kw| t.starts_with(kw)) {
            return ft_only("swig");
        }
    }
    ft_only("progress")
}

fn detect_idl(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(50)) {
        let lower = line.to_ascii_lowercase();
        if find_any(
            &lower,
            &[
                "^%s*import%s+\"unknwn\"%.idl",
                "^%s*import%s+\"objidl\"%.idl",
            ],
        ) {
            return ft_only("msidl");
        }
    }
    ft_only("idl")
}

fn is_pascal_keyword(line: &str) -> bool {
    const PASCAL_KW: &[&str] = &[
        "program",
        "unit",
        "library",
        "uses",
        "begin",
        "procedure",
        "function",
        "const",
        "type",
        "var",
    ];
    starts_with_any_word(line.trim_start(), PASCAL_KW, true)
}

fn is_pascal_comment(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with('{') || t.starts_with("(*") || t.starts_with("//")
}

fn detect_inc(
    _path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_inc") {
        return ft_only(ft);
    }
    if is_objectscript_routine(buf) {
        return ft_only("objectscript_routine");
    }
    for line in getlines(buf, 1, Some(20)) {
        if line.to_ascii_lowercase().contains("perlscript") {
            return ft_only("aspperl");
        }
        if line.contains("<%") {
            return ft_only("aspvbs");
        }
        if line.contains("<?") {
            return ft_only("php");
        }
        if find_any(&line, &["^%s{", "^%s%(%*"]) || is_pascal_keyword(&line) {
            return ft_only("pascal");
        }
        if find_any(
            &line,
            &[
                "^%s*inherit ",
                "^%s*require ",
                "^%s*%u[%w_:${}/]*%s+%??[?:+.]?=.? ",
            ],
        ) {
            return ft_only("bitbake");
        }
    }
    match detect_asm_syntax(buf) {
        Some(syntax) if !syntax.is_empty() => ft_with(
            syntax.clone(),
            vec![BufferEffect::SetBufVar {
                name: "asmsyntax".to_owned(),
                value: GlobalVal::Str(syntax),
            }],
        ),
        _ => ft_only("pov"),
    }
}

fn detect_inp(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let line1 = getline(buf, 1);
    if line1.contains("%%") {
        return ft_only("tex");
    }
    if line1.starts_with('*') {
        return ft_only("abaqus");
    }
    for line in getlines(buf, 1, Some(500)) {
        if line.to_ascii_lowercase().starts_with("header surface data") {
            return ft_only("trasys");
        }
    }
    None
}

fn detect_log(path: &str) -> Option<FiletypeMatch> {
    let lower = path.to_ascii_lowercase();
    if find_any(
        &lower,
        &[
            "upstream%.log",
            "upstream%..*%.log",
            ".*%.upstream%.log",
            "upstream%-.*%.log",
        ],
    ) {
        ft_only("upstreamlog")
    } else if find_any(
        &lower,
        &[
            "upstreaminstall%.log",
            "upstreaminstall%..*%.log",
            ".*%.upstreaminstall%.log",
        ],
    ) {
        ft_only("upstreaminstalllog")
    } else if find_any(
        &lower,
        &["usserver%.log", "usserver%..*%.log", ".*%.usserver%.log"],
    ) {
        ft_only("usserverlog")
    } else if find_any(
        &lower,
        &["usw2kagt%.log", "usw2kagt%..*%.log", ".*%.usw2kagt%.log"],
    ) {
        ft_only("usw2kagtlog")
    } else {
        None
    }
}

fn detect_ll(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let first = getline(buf, 1);
    if first.contains(';')
        || contains_word(&first, "source_filename", false)
        || contains_word(&first, "target", false)
    {
        return ft_only("llvm");
    }
    for line in getlines(buf, 1, Some(100)) {
        if line.trim_start().starts_with('%') {
            return ft_only("lex");
        }
    }
    ft_only("lifelines")
}

fn detect_lpc(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if global_truthy(host, "lpc_syntax_for_c") {
        const LPC_PREFIXES: &[&str] = &[
            "//",
            "inherit",
            "private",
            "protected",
            "nosave",
            "string",
            "object",
            "mapping",
            "mixed",
        ];
        for line in getlines(buf, 1, Some(12)) {
            if LPC_PREFIXES.iter().any(|p| line.starts_with(p)) {
                return ft_only("lpc");
            }
        }
    }
    ft_only("c")
}

fn detect_lsl(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_lsl") {
        return ft_only(ft);
    }
    if let Some((line, _)) = nextnonblank(buf, 1)
        && find_any(&line, &["^%s*%%", ":%s*trait%s*$"])
    {
        return ft_only("larch");
    }
    ft_only("lsl")
}

fn detect_m(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_m") {
        return ft_only(ft);
    }
    const OBJC_PP: &[&str] = &[
        "import", "include", "define", "if", "ifdef", "ifndef", "undef", "line", "error", "pragma",
    ];
    const OCTAVE_END: &[&str] = &[
        "end_try_catch",
        "endclassdef",
        "endenumeration",
        "endevents",
        "endmethods",
        "endparfor",
        "endproperties",
    ];

    let mut saw_comment = false;
    for line in getlines(buf, 1, Some(100)) {
        let t = line.trim_start();
        if t.starts_with("/*") {
            saw_comment = true;
        }
        let is_objc_pp = t
            .strip_prefix('#')
            .is_some_and(|rest| starts_with_any_word(rest.trim_start(), OBJC_PP, true));
        let is_objc_at_import = t
            .strip_prefix('@')
            .is_some_and(|rest| starts_with_word(rest, "import", true));
        if t.starts_with("//") || is_objc_at_import || is_objc_pp {
            return ft_only("objc");
        }
        let is_octave_end = t.split(';').any(|seg| {
            let st = seg.trim_start();
            starts_with_any_word(st, OCTAVE_END, true)
        });
        if t.starts_with('#')
            || t.starts_with("%!")
            || starts_with_word(t, "unwind_protect", true)
            || is_octave_end
        {
            return ft_only("octave");
        }
        if t.starts_with('%') {
            return ft_only("matlab");
        }
        if t.starts_with("(*") {
            return ft_only("mma");
        }
        if t.starts_with("--") || starts_with_any_word(t, &["type", "var"], true) {
            return ft_only("murphi");
        }
    }

    if saw_comment {
        ft_only("objc")
    } else {
        ft_only("matlab")
    }
}

fn detect_m4(
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    let fname = basename(path);
    let abs = host.abspath(path);
    let dir = dirname(&abs);

    if fname.ends_with("html.m4") {
        return ft_only("htmlm4");
    }
    if fname.contains("fvwm2rc") {
        return ft_only("fvwm2m4");
    }
    if fname == "aclocal.m4" {
        return ft_only("config");
    }
    if host.is_readable(&format!("{dir}/../configure.ac"))
        || host.is_readable(&format!("{dir}/configure.ac"))
    {
        return ft_only("config");
    }
    for line in getlines(buf, 1, Some(200)) {
        if find(&line, "^%s*A[CMSUT]_").is_some() {
            return ft_only("config");
        }
    }
    ft_only("m4")
}

fn detect_make(
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    let fname = basename(path);
    if fname == "BSDmakefile" {
        return ft_with(
            "make",
            vec![BufferEffect::SetBufVar {
                name: "make_flavor".to_owned(),
                value: GlobalVal::Str("bsd".to_owned()),
            }],
        );
    }
    if fname == "GNUmakefile" {
        return ft_with(
            "make",
            vec![BufferEffect::SetBufVar {
                name: "make_flavor".to_owned(),
                value: GlobalVal::Str("gnu".to_owned()),
            }],
        );
    }
    if let Some(flavor) = host.get_global("make_flavor") {
        return ft_with(
            "make",
            vec![BufferEffect::SetBufVar {
                name: "make_flavor".to_owned(),
                value: flavor,
            }],
        );
    }
    if host.get_global("make_microsoft").is_some() {
        return ft_with(
            "make",
            vec![BufferEffect::SetBufVar {
                name: "make_flavor".to_owned(),
                value: GlobalVal::Str("microsoft".to_owned()),
            }],
        );
    }

    let mut flavor: Option<&'static str> = None;
    for line in getlines(buf, 1, Some(1000)) {
        let t = line.trim_start();
        if let Some(after_bang) = t.strip_prefix('!')
            && starts_with_any_word(
                after_bang.trim_start(),
                &[
                    "if", "ifdef", "ifn", "ifndef", "include", "message", "error",
                ],
                true,
            )
        {
            flavor = Some("microsoft");
            break;
        }
        if let Some(after_dot) = line.strip_prefix('.')
            && starts_with_any_word(
                after_dot,
                &[
                    "export", "error", "for", "if", "ifdef", "ifmake", "ifndef", "ifnmake", "info",
                    "warning",
                ],
                false,
            )
        {
            flavor = Some("bsd");
            break;
        }
        let sp = line.trim_start_matches(' ');
        if starts_with_any_word(
            sp,
            &["ifeq", "ifneq", "ifdef", "ifndef", "define", "override"],
            false,
        ) || find(&line, "%$[({][a-z-]+%s+%S+").is_some()
        {
            flavor = Some("gnu");
            break;
        }
    }

    let mut effects = vec![BufferEffect::UnsetBufVar {
        name: "make_flavor".to_owned(),
    }];
    if let Some(fl) = flavor {
        effects.clear();
        effects.push(BufferEffect::SetBufVar {
            name: "make_flavor".to_owned(),
            value: GlobalVal::Str(fl.to_owned()),
        });
    }
    ft_with("make", effects)
}

fn detect_mc(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(20)) {
        let tl = line.trim_start().to_ascii_lowercase();
        if tl.starts_with('#') || tl.starts_with("dnl") {
            return ft_only("m4");
        }
        if tl.starts_with(';') {
            return ft_only("msmessages");
        }
    }
    ft_only("m4")
}

fn detect_mm(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(20)) {
        let t = line.trim_start();
        if t.starts_with("/*")
            || t.strip_prefix('@')
                .is_some_and(|r| starts_with_word(r, "import", true))
            || t.strip_prefix('#')
                .is_some_and(|r| starts_with_any_word(r.trim_start(), &["include", "import"], true))
        {
            return ft_only("objcpp");
        }
    }
    ft_only("nroff")
}

fn detect_mms(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(20)) {
        let t = line.trim_start();
        if t.starts_with('%') || t.starts_with("//") || line.starts_with('*') {
            return ft_only("mmix");
        }
        if t.starts_with('#') {
            return ft_only("make");
        }
    }
    ft_only("mmix")
}

fn is_lprolog(buf: Option<&dyn BufferLines>) -> bool {
    for line in getlines(buf, 1, None) {
        let t = line.trim_start();
        if !t.is_empty() && !t.starts_with('%') {
            let lower = line.to_ascii_lowercase();
            if let Some(idx) = lower.find("module") {
                let left_ok = idx == 0 || !is_word_char(lower.as_bytes()[idx - 1]);
                if left_ok {
                    let after = &lower[idx + "module".len()..];
                    if after.starts_with(|c: char| c.is_ascii_whitespace()) {
                        let ident = after.trim_start();
                        let wlen = ident.bytes().take_while(|&b| is_word_char(b)).count();
                        if wlen > 0 {
                            let rest = ident[wlen..].trim_start();
                            if let Some(after_dot) = rest.strip_prefix('.') {
                                let tail = after_dot.trim_start();
                                return tail.is_empty() || tail.starts_with('%');
                            }
                        }
                    }
                }
            }
            return false;
        }
    }
    false
}

fn detect_mod(
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    if global_str(host, "filetype_mod").as_deref() == Some("modula2") || is_modula2(buf) {
        return modula2_match(buf, host);
    }
    if let Some(ft) = global_str(host, "filetype_mod") {
        return ft_only(ft);
    }
    let lower_path = path.to_ascii_lowercase();
    if lower_path.ends_with("go.mod") {
        let prefix_len = lower_path.len() - "go.mod".len();
        if prefix_len == 0 || !is_word_char(lower_path.as_bytes()[prefix_len - 1]) {
            return ft_only("gomod");
        }
    }
    if is_lprolog(buf) {
        return ft_only("lprolog");
    }
    if is_rapid(buf, None) {
        return ft_only("rapid");
    }
    ft_only("modsim3")
}

fn detect_nroff(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    const MACROS: &[&str] = &["TH", "Dd", "Dt", "SH", "Sh", "de", "de1", "ds", "ds1", "so"];
    for line in getlines(buf, 1, Some(5)) {
        if let Some(rest) = line.strip_prefix('.').or_else(|| line.strip_prefix('\'')) {
            let t = rest.trim_start();
            if t.starts_with("\\\"") {
                return ft_only("nroff");
            }
            if starts_with_word(t, "ig", false) {
                return ft_only("nroff");
            }
            if MACROS.iter().any(|m| {
                t.strip_prefix(m).is_some_and(|after| {
                    after.starts_with(|c: char| c.is_ascii_whitespace())
                        && !after.trim_start().is_empty()
                })
            }) {
                return ft_only("nroff");
            }
        } else if line.starts_with("\\\"") {
            return ft_only("nroff");
        }
    }
    None
}

fn detect_patch(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let first = getline(buf, 1);
    if let Some(rest) = first.strip_prefix("From ") {
        let hex_len = rest.bytes().take_while(|b| b.is_ascii_hexdigit()).count();
        if hex_len >= 40 && &rest[hex_len..] == " Mon Sep 17 00:00:00 2001" {
            return ft_only("gitsendemail");
        }
    }
    ft_only("diff")
}

fn detect_perl(path: &str, buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let dir = dirname(path);
    let ext = path.rsplit('.').next().unwrap_or("");
    if ext == "t" && (dir == "t" || dir == "xt") {
        return ft_only("perl");
    }
    let first = getline(buf, 1);
    if first.starts_with('#') && first.to_ascii_lowercase().contains("perl") {
        return ft_only("perl");
    }
    for line in getlines(buf, 1, Some(30)) {
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("use")
            && rest.starts_with(|c: char| c.is_ascii_whitespace())
            && rest
                .trim_start()
                .as_bytes()
                .first()
                .is_some_and(|&b| is_word_char(b))
        {
            return ft_only("perl");
        }
    }
    None
}

const PROLOG_PATTERNS: &[&str] = &["^%s*:%-", "^%s*%%+%s", "^%s*%%+$", "^%s*/%*", "%.%s*$"];

fn detect_pl(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_pl") {
        return ft_only(ft);
    }
    if let Some((line, _)) = nextnonblank(buf, 1)
        && (contains_word(&line, "prolog", true) || find_any(&line, PROLOG_PATTERNS))
    {
        return ft_only("prolog");
    }
    ft_only("perl")
}

fn detect_pp(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_pp") {
        return ft_only(ft);
    }
    if let Some((line, _)) = nextnonblank(buf, 1)
        && (is_pascal_comment(&line) || is_pascal_keyword(&line))
    {
        return ft_only("pascal");
    }
    ft_only("puppet")
}

fn detect_printcap(ptcap_type: &str, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if !host.did_filetype() {
        ft_with(
            "ptcap",
            vec![BufferEffect::SetBufVar {
                name: "ptcap_type".to_owned(),
                value: GlobalVal::Str(ptcap_type.to_owned()),
            }],
        )
    } else {
        None
    }
}

fn detect_progress_pascal(
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_p") {
        return ft_only(ft);
    }
    for line in getlines(buf, 1, Some(10)) {
        if is_pascal_comment(&line) || is_pascal_keyword(&line) {
            return ft_only("pascal");
        }
        if !line.trim().is_empty() || line.starts_with("/*") {
            break;
        }
    }
    ft_only("progress")
}

fn detect_proto(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let line2 = getline(buf, 2);
    if line2.contains("/* Generated automatically */") {
        return ft_only("c");
    }
    if find(&line2, ".;$").is_some() {
        return ft_only("cpp");
    }
    if let Some((line, _)) = nextnonblank(buf, 1)
        && (contains_word(&line, "prolog", true) || find_any(&line, PROLOG_PATTERNS))
    {
        return ft_only("prolog");
    }
    None
}

fn detect_psf(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let line = getline(buf, 1).to_ascii_lowercase();
    if find_any(
        &line,
        &[
            "^%s*distribution%s*$",
            "^%s*installed_software%s*$",
            "^%s*root%s*$",
            "^%s*bundle%s*$",
            "^%s*product%s*$",
        ],
    ) {
        ft_only("psf")
    } else {
        None
    }
}

fn detect_r(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    let lines = getlines(buf, 1, Some(50));
    if contains_word(&lines.join(""), "rebol", true) {
        return ft_only("rebol");
    }
    for line in &lines {
        let t = line.trim_start();
        if t.starts_with('#') {
            return ft_only("r");
        }
        if t.starts_with("/*") {
            return ft_only("rexx");
        }
    }
    if let Some(ft) = global_str(host, "filetype_r") {
        return ft_only(ft);
    }
    ft_only("r")
}

fn detect_rules(path: &str, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    let lower = path.to_ascii_lowercase();
    if find_any(
        &lower,
        &[
            "/etc/udev/.*%.rules$",
            "/etc/udev/rules%.d/.*%.rules$",
            "/usr/lib/udev/.*%.rules$",
            "/usr/lib/udev/rules%.d/.*%.rules$",
            "/lib/udev/.*%.rules$",
            "/lib/udev/rules%.d/.*%.rules$",
        ],
    ) {
        return ft_only("udevrules");
    }
    if lower.starts_with("/etc/ufw/") {
        return ft_only("conf");
    }
    if lower.starts_with("/etc/polkit-1/rules.d") || lower.contains("/usr/share/polkit-1/rules.d") {
        return ft_only("javascript");
    }
    if let Some(config_lines) = host.read_file("/etc/udev/udev.conf") {
        let dir = dirname(&lower);
        let pat = "^%s*udev_rules%s*=%s*\"([^\"]+)/*\".*";
        for line in config_lines {
            if let Some(m) = match_first(&line, pat)
                && dir == m.trim_end_matches('/')
            {
                return ft_only("udevrules");
            }
        }
    }
    ft_only("hog")
}

fn detect_sig(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_sig") {
        return ft_only(ft);
    }
    if let Some((line, _)) = nextnonblank(buf, 1) {
        if find_any(&line, &["^%s*/%*", "^%s*%%", "^%s*sig%s+%a"]) {
            return ft_only("lprolog");
        }
        if find_any(
            &line,
            &["^%s*%(%*", "^%s*signature%s+%a", "^%s*structure%s+%a"],
        ) {
            return ft_only("sml");
        }
    }
    None
}

fn detect_sc(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(25)) {
        if find_any(
            &line,
            &[
                "var%s<",
                "classvar%s<",
                "%^this.*",
                "|%w+|",
                "%+%s%w*%s{",
                "%*ar%s",
            ],
        ) {
            return ft_only("supercollider");
        }
    }
    ft_only("scala")
}

fn detect_scd(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let line = getline(buf, 1);
    let first = "^%S+%(%d[0-9A-Za-z]*%)";
    let opt = "%s+\"[^\"]*\"";
    let p1 = format!("{first}$");
    let p2 = format!("{first}{opt}$");
    let p3 = format!("{first}{opt}{opt}$");
    if find(&line, &p1).is_some() || find(&line, &p2).is_some() || find(&line, &p3).is_some() {
        ft_only("scdoc")
    } else {
        ft_only("supercollider")
    }
}

fn detect_sgml(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    let lines = getlines(buf, 1, Some(5)).join("");
    if lines.contains("linuxdoc") {
        ft_only("sgmllnx")
    } else if find(&lines, "<!DOCTYPE.*DocBook").is_some() {
        ft_with(
            "docbk",
            vec![
                BufferEffect::SetBufVar {
                    name: "docbk_type".to_owned(),
                    value: GlobalVal::Str("sgml".to_owned()),
                },
                BufferEffect::SetBufVar {
                    name: "docbk_ver".to_owned(),
                    value: GlobalVal::Int(4),
                },
            ],
        )
    } else {
        ft_only("sgml")
    }
}

fn hashbang_contains_word(line: &str, word: &str) -> bool {
    if let Some(after) = line.strip_prefix("#!") {
        let mut chars = after.chars();
        if chars.next().is_some() && chars.next().is_some() {
            return contains_word(chars.as_str(), word, false);
        }
    }
    false
}

fn detect_sh(
    path: &str,
    contents: &[String],
    name: Option<&str>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    if host.did_filetype() {
        return None;
    }
    if let Some(ignore_pat) = global_str(host, "ft_ignore_pat")
        && find(path, &ignore_pat).is_some()
    {
        return None;
    }

    let name = name.unwrap_or_else(|| contents.first().map(String::as_str).unwrap_or(""));
    if name == "csh" || hashbang_contains_word(name, "csh") {
        return detect_shell(path, contents, Some("csh"), host);
    }
    if name == "tcsh" || hashbang_contains_word(name, "tcsh") {
        return detect_shell(path, contents, Some("tcsh"), host);
    }
    if name == "zsh" || hashbang_contains_word(name, "zsh") {
        return detect_shell(path, contents, Some("zsh"), host);
    }

    let mut effects = Vec::new();
    if name == "ksh" || hashbang_contains_word(name, "ksh") {
        effects.push(BufferEffect::SetBufVar {
            name: "is_kornshell".to_owned(),
            value: GlobalVal::Int(1),
        });
        effects.push(BufferEffect::UnsetBufVar {
            name: "is_bash".to_owned(),
        });
        effects.push(BufferEffect::UnsetBufVar {
            name: "is_sh".to_owned(),
        });
    } else if global_truthy(host, "bash_is_sh")
        || name == "bash"
        || name == "bash2"
        || hashbang_contains_word(name, "bash")
        || hashbang_contains_word(name, "bash2")
    {
        effects.push(BufferEffect::SetBufVar {
            name: "is_bash".to_owned(),
            value: GlobalVal::Int(1),
        });
        effects.push(BufferEffect::UnsetBufVar {
            name: "is_kornshell".to_owned(),
        });
        effects.push(BufferEffect::UnsetBufVar {
            name: "is_sh".to_owned(),
        });
    } else if name == "sh"
        || name == "dash"
        || hashbang_contains_word(name, "sh")
        || hashbang_contains_word(name, "dash")
    {
        effects.push(BufferEffect::SetBufVar {
            name: "is_sh".to_owned(),
            value: GlobalVal::Int(1),
        });
        effects.push(BufferEffect::UnsetBufVar {
            name: "is_kornshell".to_owned(),
        });
        effects.push(BufferEffect::UnsetBufVar {
            name: "is_bash".to_owned(),
        });
    }

    let mut res = detect_shell(path, contents, Some("sh"), host)?;
    res.effects.extend(effects);
    Some(res)
}

/// Checks shell scripts for `exec tclsh` / `exec wish` trampolines.
pub fn detect_shell(
    path: &str,
    contents: &[String],
    name: Option<&str>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    if host.did_filetype() {
        return None;
    }
    if let Some(ignore_pat) = global_str(host, "ft_ignore_pat")
        && host.vim_regex_match(&ignore_pat, path)
    {
        return None;
    }

    let mut prev_line = String::new();
    for (idx, raw) in contents.iter().enumerate() {
        if idx == 0 {
            continue;
        }
        let line = raw.to_ascii_lowercase();
        if find(&line, "%s*exec%s").is_some() && find(&prev_line, "^%s*#.*\\$").is_none() {
            let n = gsub(&line, "%s*exec%s+([^ ]*/)?", "", Some(1));
            if contains_word(&n, "tclsh", true) || contains_word(&n, "wish", true) {
                return ft_only("tcl");
            }
        }
        prev_line = line;
    }
    name.and_then(ft_only)
}

fn detect_sil(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(100)) {
        let t = line.trim_start();
        if t.starts_with('\\') || t.starts_with('%') {
            return ft_only("sile");
        }
        if !t.is_empty() {
            return ft_only("sil");
        }
    }
    ft_only("sil")
}

fn detect_src(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_src") {
        return ft_only(ft);
    }
    if let Some((line, _)) = nextnonblank(buf, 1) {
        let t = line.trim_start();
        if find(t, "^&%w+").is_some() {
            return ft_only("krl");
        }
        let tl = t.to_ascii_lowercase();
        let after_global = if let Some(r) = tl.strip_prefix("global") {
            if r.starts_with(|c: char| c.is_ascii_whitespace()) {
                r.trim_start()
            } else {
                tl.as_str()
            }
        } else {
            tl.as_str()
        };
        if starts_with_any_word(after_global, &["def", "deffct"], false) {
            return ft_only("krl");
        }
    }
    None
}

fn detect_tex(
    path: &str,
    buf: Option<&dyn BufferLines>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    let format = if let Some(fmt) = match_first(&getline(buf, 1), "^%%&%s*(%a+)") {
        let lower = fmt.to_ascii_lowercase();
        lower.replacen("pdf", "", 1)
    } else if find(&path.to_ascii_lowercase(), "tex/context/.*/.*%.tex").is_some() {
        return ft_only("context");
    } else {
        let default_fmt = global_str(host, "tex_flavor").unwrap_or_else(|| "plaintex".to_owned());
        const LATEX_KW: &[&str] = &["documentclass", "usepackage", "newcommand", "renewcommand"];
        const CONTEXT_PREFIX: &[&str] = &[
            "start", "setup", "stelle", "verwende", "stel", "gebruik", "usa", "imposta", "regle",
        ];
        const CONTEXT_EXACT: &[&str] = &[
            "usemodule",
            "enablemode",
            "enableregime",
            "setvariables",
            "useencoding",
            "usesymbols",
            "utilisemodule",
        ];

        let first_1000 = getlines(buf, 1, Some(1000));
        if let Some((idx, _)) = first_1000
            .iter()
            .enumerate()
            .find(|(_, l)| find(l, "^%s*%%%S").is_none())
        {
            let start = idx + 1;
            for line in getlines(buf, start, Some(start + 1000)) {
                let t = line.trim_start();
                if let Some(after_bs) = t.strip_prefix('\\') {
                    let al = after_bs.to_ascii_lowercase();
                    if al.starts_with("begin{") || starts_with_any_word(&al, LATEX_KW, false) {
                        return ft_only("tex");
                    }
                    if CONTEXT_EXACT.iter().any(|c| al.starts_with(c))
                        || CONTEXT_PREFIX.iter().any(|p| {
                            al.strip_prefix(p).is_some_and(|r| {
                                r.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                            })
                        })
                    {
                        return ft_only("context");
                    }
                }
            }
        }
        default_fmt
    };

    match format.as_str() {
        "plain" => ft_only("plaintex"),
        "plaintex" | "context" => ft_only(format),
        _ => ft_only("tex"),
    }
}

fn detect_typ(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if let Some(ft) = global_str(host, "filetype_typ") {
        return ft_only(ft);
    }
    for line in getlines(buf, 1, Some(200)) {
        if find_any(
            &line,
            &[
                "^CASE[%s]?=[%s]?SAME$",
                "^CASE[%s]?=[%s]?LOWER$",
                "^CASE[%s]?=[%s]?UPPER$",
                "^CASE[%s]?=[%s]?OPPOSITE$",
                "^TYPE%s",
            ],
        ) {
            return ft_only("sql");
        }
    }
    ft_only("typst")
}

fn detect_uci(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(3)) {
        if find_any(
            &line,
            &["^%s*[cp]%s+%S", "^%s*config%s+%S", "^%s*package%s+%S"],
        ) {
            return ft_only("uci");
        }
        if !line.trim().is_empty() && !line.trim_start().starts_with('#') {
            break;
        }
    }
    None
}

fn detect_v(buf: Option<&dyn BufferLines>, host: &dyn FiletypeHost) -> Option<FiletypeMatch> {
    if host.did_filetype() {
        return None;
    }
    if let Some(ft) = global_str(host, "filetype_v") {
        return ft_only(ft);
    }
    let mut in_comment = false;
    for line in getlines(buf, 1, Some(500)) {
        if line.trim_start().starts_with("/*") {
            in_comment = true;
        }
        if in_comment {
            if line.contains("*/") {
                in_comment = false;
            }
        } else if !line.trim_start().starts_with("//") {
            if (find(&line, "%.%s*$").is_some() && find(&line, "/[/*]").is_none())
                || (line.contains("(*") && find(&line, "/[/*].*%(%*").is_none())
            {
                return ft_only("coq");
            }
            if find_any(&line, &[";%s*$", ";%s*/[/*]", "^%s*module%s+%w+%s*%("]) {
                return ft_only("verilog");
            }
        }
    }
    ft_only("v")
}

fn detect_xml(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(100)) {
        let is_docbook4 = find(&line, "<!DOCTYPE.*DocBook").is_some();
        let lower = line.to_ascii_lowercase();
        let is_docbook5 = lower.contains(" xmlns=\"http://docbook.org/ns/docbook\"");
        if is_docbook4 || is_docbook5 {
            return ft_with(
                "docbk",
                vec![
                    BufferEffect::SetBufVar {
                        name: "docbk_type".to_owned(),
                        value: GlobalVal::Str("xml".to_owned()),
                    },
                    BufferEffect::SetBufVar {
                        name: "docbk_ver".to_owned(),
                        value: GlobalVal::Int(if is_docbook4 { 4 } else { 5 }),
                    },
                ],
            );
        }
        if lower.contains("xmlns:xbl=\"http://www.mozilla.org/xbl\"") {
            return ft_only("xbl");
        }
    }
    ft_only("xml")
}

fn detect_y(buf: Option<&dyn BufferLines>) -> Option<FiletypeMatch> {
    for line in getlines(buf, 1, Some(100)) {
        let t = line.trim_start();
        if t.starts_with('%') {
            return ft_only("yacc");
        }
        if (t.starts_with('#') || starts_with_word(t, "class", true))
            && find(&line.to_ascii_lowercase(), "^%s*#%s*include").is_none()
        {
            return ft_only("racc");
        }
    }
    ft_only("yacc")
}

// ---------------------------------------------------------------------------
// Content-based detection (`detect.match_contents`)
// ---------------------------------------------------------------------------

/// Matches a filetype from buffer contents (hashbangs, magic headers, diff, XML, etc.).
pub fn match_contents<F>(
    contents: &[String],
    path: Option<&str>,
    host: &dyn FiletypeHost,
    dispatch_extension: F,
) -> Option<FiletypeMatch>
where
    F: Fn(&str) -> Option<FiletypeMatch>,
{
    let first_line = contents.first()?;
    if first_line.starts_with("#!") {
        match_from_hashbang(contents, path.unwrap_or(""), host, dispatch_extension)
    } else {
        match_from_text(contents, path, host)
    }
}

fn normalize_env_hashbang(first_line: &str) -> String {
    let mut s = first_line.to_owned();
    let after_bang = s.strip_prefix("#!").unwrap_or(&s);
    let trimmed = after_bang.trim_start();
    // Check `^#!\s*\S*\<env\s`
    let has_env = trimmed
        .split_once(char::is_whitespace)
        .is_some_and(|(cmd, _)| cmd == "env" || cmd.ends_with("/env") || cmd.ends_with("\\env"));
    if !has_env {
        return s;
    }

    // Strip `--split-string `, `--split-string=`, `VAR=VAL `, `-i`/`-S`/`--ignore-environment`, and `env `
    let mut parts = Vec::new();
    let mut tokens = s.split_whitespace();
    if let Some(first_tok) = tokens.next() {
        parts.push(first_tok.to_owned());
    }
    let mut saw_env = false;
    let mut skip_env_opts = false;
    for tok in tokens {
        if !saw_env {
            if tok == "env" {
                saw_env = true;
                skip_env_opts = true;
                continue;
            }
            if parts[0].ends_with("/env") || parts[0].ends_with("\\env") {
                saw_env = true;
                skip_env_opts = true;
                // Fall through to inspect this token as an env option
            } else {
                parts.push(tok.to_owned());
                continue;
            }
        }
        if skip_env_opts {
            if tok == "--split-string" || tok == "--ignore-environment" {
                continue;
            }
            if let Some(rest) = tok.strip_prefix("--split-string=") {
                if !rest.is_empty() {
                    parts.push(rest.to_owned());
                    skip_env_opts = false;
                }
                continue;
            }
            if tok.starts_with('-')
                && tok.len() >= 2
                && tok[1..].bytes().all(|b| b == b'i' || b == b'S')
            {
                continue;
            }
            if let Some((lhs, _)) = tok.split_once('=')
                && !lhs.is_empty()
                && lhs.bytes().all(is_word_char)
            {
                continue;
            }
            skip_env_opts = false;
        }
        parts.push(tok.to_owned());
    }
    if parts[0].ends_with("/env") {
        let prefix = parts[0].trim_end_matches("env").to_owned();
        if parts.len() >= 2 {
            let prog = parts.remove(1);
            parts[0] = format!("{prefix}{prog}");
        }
    } else if parts[0] == "#!env" && parts.len() >= 2 {
        let prog = parts.remove(1);
        parts[0] = format!("#!{prog}");
    }
    s = parts.join(" ");
    s
}

fn extract_hashbang_program(first_line: &str) -> String {
    let after = first_line
        .strip_prefix("#!")
        .unwrap_or(first_line)
        .trim_start();
    // PC-style drive letter path: `#!c:/program files/perl [args]`
    if find(first_line, "^#!%s*%a:[/\\]").is_some()
        && let Some(idx) = after.rfind(['/', '\\'])
    {
        let rest = &after[idx + 1..];
        let end = rest.bytes().take_while(|&b| is_word_char(b)).count();
        return rest[..end].to_owned();
    }
    // First token
    let first_tok = after.split_whitespace().next().unwrap_or("");
    if let Some(idx) = first_tok.rfind(['/', '\\']) {
        first_tok[idx + 1..].to_owned()
    } else {
        first_tok.to_owned()
    }
}

fn match_from_hashbang<F>(
    contents: &[String],
    path: &str,
    host: &dyn FiletypeHost,
    dispatch_extension: F,
) -> Option<FiletypeMatch>
where
    F: Fn(&str) -> Option<FiletypeMatch>,
{
    let first_line = normalize_env_hashbang(contents.first()?);
    let mut name = extract_hashbang_program(&first_line);

    // tcl scripts may have #!/bin/sh on line 1 and "exec wish" on line 3
    if contents.get(2).is_some_and(|l| l.starts_with("exec wish")) {
        name = "wish".to_owned();
    }

    if is_bourne_shell_name(&name) {
        return detect_sh(path, contents, Some(&first_line), host);
    }
    if starts_with_word(&name, "csh", false) {
        let ft = global_str(host, "filetype_csh").unwrap_or_else(|| "csh".to_owned());
        return detect_shell(path, contents, Some(&ft), host);
    }
    if starts_with_word(&name, "tcsh", false) {
        return detect_shell(path, contents, Some("tcsh"), host);
    }

    if let Some(ft) = match_hashbang_table(&name) {
        return ft_only(ft);
    }

    dispatch_extension(&name)
}

fn is_bourne_shell_name(name: &str) -> bool {
    if starts_with_word(name, "sh", false) || starts_with_word(name, "dash", false) {
        return true;
    }
    for prefix in ["bash", "ksh"] {
        if let Some(rest) = name.strip_prefix(prefix) {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if rest
                .as_bytes()
                .get(digits)
                .is_none_or(|&b| !is_word_char(b))
            {
                return true;
            }
        }
    }
    false
}

fn match_hashbang_table(name: &str) -> Option<&'static str> {
    if starts_with_word(name, "zsh", false) {
        return Some("zsh");
    }
    if starts_with_any_word(
        name,
        &["tclsh", "wish", "expectk", "itclsh", "itkwish"],
        false,
    ) {
        return Some("tcl");
    }
    if starts_with_word(name, "expect", false) {
        return Some("expect");
    }
    if starts_with_word(name, "gnuplot", false) {
        return Some("gnuplot");
    }
    if name.ends_with("make") || contains_word(name, "make", false) {
        return Some("make");
    }
    if let Some(rest) = name.strip_prefix("pike")
        && (rest.is_empty()
            || rest.as_bytes()[0].is_ascii_digit()
            || !is_word_char(rest.as_bytes()[0]))
    {
        return Some("pike");
    }
    if name.contains("lua") {
        return Some("lua");
    }
    if name.contains("perl") {
        return Some("perl");
    }
    if name.contains("php") {
        return Some("php");
    }
    if name.contains("python") {
        return Some("python");
    }
    if starts_with_word(name, "groovy", false) {
        return Some("groovy");
    }
    if name.contains("raku") {
        return Some("raku");
    }
    if name.contains("ruby") {
        return Some("ruby");
    }
    if contains_word(name, "node", false)
        || contains_word(name, "nodejs", false)
        || name.ends_with("js")
        || contains_word(name, "rhino", false)
    {
        return Some("javascript");
    }
    if name.contains("just") {
        return Some("just");
    }
    if starts_with_word(name, "bc", false) {
        return Some("bc");
    }
    if name.ends_with("sed") || contains_word(name, "sed", false) {
        return Some("sed");
    }
    if name.contains("ocaml") {
        return Some("ocaml");
    }
    if name.ends_with("awk") || contains_word(name, "awk", false) {
        return Some("awk");
    }
    if name.contains("wml") {
        return Some("wml");
    }
    if name.contains("scheme") || name.contains("guile") {
        return Some("scheme");
    }
    if name.contains("cfengine") {
        return Some("cfengine");
    }
    if name.contains("escript") {
        return Some("erlang");
    }
    if name.contains("haskell") {
        return Some("haskell");
    }
    if name.contains("clojure") {
        return Some("clojure");
    }
    if name.ends_with("scala") || contains_word(name, "scala", false) {
        return Some("scala");
    }
    if name.ends_with("instantfpc") || contains_word(name, "instantfpc", false) {
        return Some("pascal");
    }
    if name.ends_with("fennel") || contains_word(name, "fennel", false) {
        return Some("fennel");
    }
    if name.ends_with("rsc") || contains_word(name, "rsc", false) {
        return Some("routeros");
    }
    if name.ends_with("fish") || contains_word(name, "fish", false) {
        return Some("fish");
    }
    if name.ends_with("gforth") || contains_word(name, "gforth", false) {
        return Some("forth");
    }
    if name.ends_with("icon") || contains_word(name, "icon", false) {
        return Some("icon");
    }
    if name.contains("nix-shell") {
        return Some("nix");
    }
    if starts_with_word(name, "crystal", false) {
        return Some("crystal");
    }
    if starts_with_any_word(name, &["rexx", "regina"], false) {
        return Some("rexx");
    }
    if starts_with_word(name, "janet", false) {
        return Some("janet");
    }
    if starts_with_word(name, "dart", false) {
        return Some("dart");
    }
    if starts_with_word(name, "execlineb", false) {
        return Some("execline");
    }
    if starts_with_word(name, "bpftrace", false) {
        return Some("bpftrace");
    }
    if starts_with_word(name, "vim", false) {
        return Some("vim");
    }
    None
}

fn match_from_text(
    contents: &[String],
    path: Option<&str>,
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    let line1 = contents.first()?;
    if line1 == ":" {
        return detect_sh(path.unwrap_or(""), contents, None, host);
    }

    // Zsh `emulate [-L|-R] [c|k|z]sh`
    for line in contents {
        let t = line.trim_start();
        if let Some(after) = t.strip_prefix("emulate")
            && after.starts_with(|c: char| c.is_ascii_whitespace())
        {
            let mut rest = after.trim_start();
            if let Some(after_flag) = rest.strip_prefix("-L").or_else(|| rest.strip_prefix("-R"))
                && after_flag.starts_with(|c: char| c.is_ascii_whitespace())
            {
                rest = after_flag.trim_start();
            }
            if starts_with_any_word(rest, &["sh", "csh", "ksh", "zsh"], false) {
                return ft_only("zsh");
            }
        }
    }

    // Zsh completion/autoload
    if starts_with_word(line1, "#compdef", false) || starts_with_word(line1, "#autoload", false) {
        return ft_only("zsh");
    }
    // ELM Mail files
    if find_any(
        line1,
        &[
            "^From [a-zA-Z][a-zA-Z_0-9%.=%-]*(@[^ ]*)? .* 19%d%d$",
            "^From [a-zA-Z][a-zA-Z_0-9%.=%-]*(@[^ ]*)? .* 20%d%d$",
            "^From %- .* 19%d%d$",
            "^From %- .* 20%d%d$",
            "^[Rr][Ee][Tt][Uu][Rr][Nn]%-[Pp][Aa][Tt][Hh]:%s<.*@.*>$",
        ],
    ) {
        return ft_only("mail");
    }
    // Mason
    if find(line1, "^<[%%&].*>").is_some() {
        return ft_only("mason");
    }
    // Vim scripts
    if find(line1, "^\" *[vV]im$").is_some() {
        return ft_only("vim");
    }
    // C++ Emacs mode line
    if find(line1, "%-%*%-.*[cC]%+%+.*%-%*%-").is_some() {
        return ft_only("cpp");
    }
    // LambdaMOO
    if let Some(rest) = line1.strip_prefix("** LambdaMOO Database, Format Version ")
        && let Some(ver) = rest.strip_suffix(" **")
        && !ver.is_empty()
        && ver.bytes().all(|b| b.is_ascii_digit())
        && !matches!(ver, "1" | "2" | "3")
    {
        return ft_only("moo");
    }
    // Diff formats
    if is_diff_content(contents) {
        return ft_only("diff");
    }
    // PostScript
    if find(line1, "^%%![ \t]*PS").is_some() {
        return ft_only("postscr");
    }
    // m4 / AmigaDos
    if contents
        .iter()
        .any(|l| starts_with_word(l.trim_start(), "dnl", false))
    {
        return ft_only("m4");
    }
    if host.get_env("TERM").as_deref() == Some("amiga") {
        let l1 = line1.to_ascii_lowercase();
        if l1.starts_with(';') || l1.starts_with(".bra") {
            return ft_only("amiga");
        }
    }
    // SiCAD
    if find(&line1.to_ascii_lowercase(), "^ *proc[nd] *$").is_some() {
        return ft_only("sicad");
    }
    // Purify
    if line1.starts_with("****  Purify") {
        return ft_only("purifylog");
    }
    // XML / XHTML / HTML
    if find(line1, "<%?%s*xml.*%?>").is_some() {
        return ft_only("xml");
    }
    if contains_word(line1, "DTD", false) && find(line1, "DTD%s+XHTML%s").is_some() {
        return ft_only("xhtml");
    }
    let l1_lower = line1.to_ascii_lowercase();
    if let Some(idx) = l1_lower.find("<!doctype") {
        let after = &l1_lower[idx + "<!doctype".len()..];
        if after.starts_with(|c: char| c.is_ascii_whitespace())
            && starts_with_word(after.trim_start(), "html", false)
        {
            return ft_only("html");
        }
    }
    // PDF
    if line1.starts_with("%PDF-") {
        return ft_only("pdf");
    }
    // XXD
    if find(line1, "^%x%x%x%x%x%x%x: %x%x ?%x%x ?%x%x ?%x%x ").is_some() {
        return ft_only("xxd");
    }
    // RCS log
    if contents.iter().take(2).any(|l| l.starts_with("RCS file:")) {
        return ft_only("rcslog");
    }
    // CVS commit
    if contents.get(1).is_some_and(|l| l.starts_with("CVS:"))
        || contents.last().is_some_and(|l| l.starts_with("CVS: "))
    {
        return ft_only("cvs");
    }
    // Prescribe / Send-pr / SNNS
    if line1.starts_with("!R!") {
        return ft_only("prescribe");
    }
    if line1.starts_with("SEND-PR:") {
        return ft_only("sendpr");
    }
    if line1.starts_with("SNNS network definition file") {
        return ft_only("snnsnet");
    }
    if line1.starts_with("SNNS pattern definition file") {
        return ft_only("snnspat");
    }
    if line1.starts_with("SNNS result file") {
        return ft_only("snnsres");
    }
    // Virata
    if contents
        .iter()
        .take(5)
        .any(|l| find(l, "^%%.-[Vv]irata").is_some())
    {
        return ft_only("virata");
    }
    // strace
    if (line1.contains("execve(") && find(line1, "^[0-9:%. ]*execve%(").is_some())
        || line1.starts_with("__libc_start_main")
    {
        return ft_only("strace");
    }
    // VSE JCL
    if starts_with_word(line1, "* $$ JOB", false)
        || (line1.starts_with("//")
            && starts_with_word(line1[2..].trim_start_matches(' '), "JOB", false))
    {
        return ft_only("vsejcl");
    }
    // TAK / SINDA
    if contents
        .get(3)
        .is_some_and(|l| l.contains("K & K  Associates"))
        || contents.get(1).is_some_and(|l| l.contains("TAK 2000"))
    {
        return ft_only("takout");
    }
    if contents
        .get(2)
        .is_some_and(|l| l.contains("S Y S T E M S   I M P R O V E D "))
    {
        return ft_only("syndaout");
    }
    if contents.get(5).is_some_and(|l| l.contains("Run Date: ")) {
        return ft_only("takcmp");
    }
    if contents
        .get(8)
        .is_some_and(|l| l.contains("Node    File  1"))
    {
        return ft_only("sindacmp");
    }
    // DNS zone / BAAN
    if contents.len() >= 4 {
        let joined4 = format!(
            "{}{}{}{}",
            contents[0], contents[1], contents[2], contents[3]
        );
        if find_any(
            &joined4,
            &[
                "^; <<>> DiG [0-9%.]+.* <<>>",
                "%$ORIGIN",
                "%$TTL",
                "IN%s+SOA",
            ],
        ) {
            return ft_only("bindzone");
        }
    }
    if (contents[0].contains("|*") && contents.get(1).is_some_and(|l| l.contains("VRC ")))
        || (contents.get(1).is_some_and(|l| l.contains("|*"))
            && contents.get(2).is_some_and(|l| l.contains("VRC ")))
    {
        return ft_only("baan");
    }
    // Valgrind
    if find(line1, "^==%d+== valgrind").is_some()
        || contents
            .get(2)
            .is_some_and(|l| find(l, "^==%d+== Using valgrind").is_some())
    {
        return ft_only("valgrind");
    }
    // Go docs
    if line1.ends_with("PACKAGE DOCUMENTATION") {
        return ft_only("godoc");
    }
    // RenderMan
    if line1.starts_with("##RenderMan") {
        return ft_only("rib");
    }
    // Scheme
    if contents
        .iter()
        .take(2)
        .any(|l| find(l, "exec%s+%S*scheme").is_some())
    {
        return ft_only("scheme");
    }
    // Git output
    if is_git_output_line(line1) {
        return ft_only("git");
    }
    // Gprof
    if line1 == "Flat profile:"
        && contents.get(1).is_some_and(String::is_empty)
        && contents
            .get(2)
            .is_some_and(|l| find(l, "^Each sample counts as .* seconds%.$").is_some())
    {
        return ft_only("gprof");
    }
    // Erlang terms
    if find(&l1_lower, "%-%*%-.*erlang.*%-%*%-").is_some() {
        return ft_only("erlang");
    }
    // YAML
    if line1.starts_with("%YAML") {
        return ft_only("yaml");
    }
    // MikroTik RouterOS
    if find(line1, "^#.*by RouterOS").is_some() {
        return ft_only("routeros");
    }
    // Sed
    if line1 == "#n" || find(line1, "^#n%s").is_some() {
        return ft_only("sed");
    }
    // Terminfo
    if find(line1, "^#%s+Reconstructed via infocmp from file:").is_some() {
        return ft_only("terminfo");
    }
    // Info
    if find_any(
        line1,
        &[
            "^File: .*%.info,  Node: .*,  Next: .*,  Up: ",
            "^File: .*%.info,  Node: .*,  Prev: .*,  Up: ",
            "This is the top of the INFO tree.",
        ],
    ) {
        return ft_only("info");
    }

    // CVS diff & FDCC locale files
    cvs_diff_or_fdcc(path, contents)
}

fn is_diff_content(contents: &[String]) -> bool {
    let l1 = contents.first().map(String::as_str).unwrap_or("");
    let l2 = contents.get(1).map(String::as_str).unwrap_or("");
    let l3 = contents.get(2).map(String::as_str).unwrap_or("");
    let l4 = contents.get(3).map(String::as_str).unwrap_or("");

    if starts_with_word(l1, "diff", false)
        || l1.starts_with("Only in ")
        || l1.starts_with("# It was generated by makepatch ")
        || l1.starts_with("# HG changeset patch")
        || find(l1, "^%d+[,%d]*[cda]%d+[,%d]*$").is_some()
        || find(l1, "^Index:%s+%S+\r?$").is_some()
        || find(l1, "^===== %S+ %d+%.%d+ vs edited").is_some()
        || find(l1, "^==== //%S+#%d+").is_some()
    {
        return true;
    }
    if (l1.starts_with("--- ") && l2.starts_with("+++ "))
        || (l1.starts_with("* looking for ") && l2.starts_with("* comparing to "))
        || (l1.starts_with("*** ") && l2.starts_with("--- "))
        || (l1.starts_with("=== ")
            && ((l2.starts_with(&"=".repeat(66))
                && l3.starts_with("-- ")
                && l4.starts_with("+++"))
                || (l2.starts_with("--- ") && l3.starts_with("+++ "))))
        || find_any(
            l1,
            &[
                "^=== removed",
                "^=== added",
                "^=== renamed",
                "^=== modified",
            ],
        )
    {
        return true;
    }
    false
}

fn is_git_output_line(line: &str) -> bool {
    for prefix in ["commit ", "tree ", "object "] {
        if let Some(rest) = line.strip_prefix(prefix) {
            let hex_len = rest.bytes().take_while(u8::is_ascii_hexdigit).count();
            if hex_len >= 40
                && rest
                    .as_bytes()
                    .get(hex_len)
                    .is_none_or(|&b| !is_word_char(b))
            {
                return true;
            }
        }
    }
    if let Some(rest) = line.strip_prefix("tag ")
        && !rest.is_empty()
        && !rest.contains(char::is_whitespace)
    {
        return true;
    }
    false
}

fn cvs_diff_or_fdcc(path: Option<&str>, contents: &[String]) -> Option<FiletypeMatch> {
    const LC_HEADERS: &[&str] = &[
        "LC_IDENTIFICATION",
        "LC_CTYPE",
        "LC_COLLATE",
        "LC_MONETARY",
        "LC_NUMERIC",
        "LC_TIME",
        "LC_MESSAGES",
        "LC_PAPER",
        "LC_TELEPHONE",
        "LC_MEASUREMENT",
        "LC_NAME",
        "LC_ADDRESS",
    ];
    for line in contents {
        if !line.starts_with("? ") {
            if find(line, "^Index:%s+%S+$").is_some() {
                return ft_only("diff");
            }
            if let Some(p) = path
                && find_any(
                    p,
                    &[
                        "%a%a_%a%a$",
                        "%a%a_%a%a[%.@]",
                        "%a%a_%a%ai18n$",
                        "%a%a_%a%aPOSIX$",
                        "%a%a_%a%atranslit_",
                    ],
                )
            {
                for l in contents.iter().take(100) {
                    if LC_HEADERS.contains(&l.as_str()) {
                        return ft_only("fdcc");
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_word_handles_multibyte_utf8_without_panicking() {
        // "* $$ JOB" is 8 bytes; byte 8 falls inside '🙂' (bytes 7..11).
        assert!(!starts_with_word("한글 🙂", "* $$ JOB", false));
        assert!(!starts_with_word("한글 🙂", "* $$ JOB", true));
        assert!(starts_with_word("* $$ JOB rest", "* $$ JOB", false));
        assert!(starts_with_word("job rest", "JOB", true));
        assert!(!starts_with_word("jobname", "job", false));
    }

    #[test]
    fn hashbang_contains_word_handles_multibyte_utf8_without_panicking() {
        // "#!한" has 3 bytes after "#!", so byte 2 falls inside '한'.
        assert!(!hashbang_contains_word("#!한", "sh"));
        assert!(!hashbang_contains_word("#!한글", "sh"));
        assert!(hashbang_contains_word("#!/bin/sh", "sh"));
    }
}
