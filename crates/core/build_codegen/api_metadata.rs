//! Pure-Rust replacement for Neovim's `src/gen/gen_api_metadata.lua` (plus the
//! UI event metadata extraction from `src/gen/gen_api_ui_events.lua`).
//!
//! Encodes the MessagePack `packed_api_metadata` blob directly from:
//! - `api_dispatch::ExportedFunction` list
//! - `spec/api/ui_events.in.h`
//! - `spec/api/ui.h` (`ui_ext_names[]`)
//! - `spec/version.txt` (`NVIM_VERSION_*`, `NVIM_API_*`)

use std::fs;
use std::path::{Path, PathBuf};

use super::api_dispatch::ExportedFunction;
use super::c_grammar::{CItem, parse_c_file};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedUiEvent {
    pub name: String,
    pub parameters: Vec<(String, String)>,
    pub since: i64,
    pub deprecated_since: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NvimVersion {
    pub major: i64,
    pub minor: i64,
    pub patch: i64,
    pub prerelease: bool,
    pub api_level: i64,
    pub api_compatible: i64,
    pub api_prerelease: bool,
    pub build: String,
}

pub fn parse_ui_events(ui_events_src: &str) -> Vec<ExportedUiEvent> {
    let mut out = Vec::new();
    for item in parse_c_file(ui_events_src) {
        let CItem::Proto(ev) = item else {
            continue;
        };
        if ev.noexport {
            continue;
        }
        assert_eq!(
            ev.return_type, "void",
            "ui event {} must return void",
            ev.name
        );
        let since = ev
            .since
            .unwrap_or_else(|| panic!("ui event {} lacks FUNC_API_SINCE", ev.name));
        let parameters = ev
            .parameters
            .into_iter()
            .map(|(ty, name)| {
                let mapped = if ty == "HlAttrs" || ty == "Dict" {
                    "Dictionary".to_owned()
                } else {
                    ty
                };
                (mapped, name)
            })
            .collect();
        out.push(ExportedUiEvent {
            name: ev.name,
            parameters,
            since,
            deprecated_since: ev.deprecated_since,
        });
    }
    out
}

pub fn parse_ui_options(ui_h_src: &str) -> Vec<String> {
    let start = ui_h_src
        .find("ui_ext_names[]")
        .expect("ui_ext_names[] in api/ui.h");
    let brace = start + ui_h_src[start..].find('{').expect("ui_ext_names {") + 1;
    let end = brace + ui_h_src[brace..].find('}').expect("ui_ext_names }");
    let body = &ui_h_src[brace..end];

    let mut opts = vec!["rgb".to_owned()];
    let mut rest = body;
    while let Some(q1) = rest.find('"') {
        let after = &rest[q1 + 1..];
        let q2 = after.find('"').expect("closing quote in ui_ext_names");
        let name = &after[..q2];
        if !name.is_empty()
            && name.as_bytes()[0].is_ascii_lowercase()
            && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        {
            opts.push(name.to_owned());
        }
        rest = &after[q2 + 1..];
    }
    opts
}

pub fn parse_version_from_cmake(cmake_src: &str) -> NvimVersion {
    let get_var = |var: &str| -> String {
        let prefix = format!("set({var} ");
        for line in cmake_src.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix(&prefix) {
                let close = rest.find(')').expect("set(...) closing paren");
                return rest[..close].trim().to_owned();
            }
        }
        panic!("missing CMake variable {var}");
    };
    let major: i64 = get_var("NVIM_VERSION_MAJOR").parse().expect("major");
    let minor: i64 = get_var("NVIM_VERSION_MINOR").parse().expect("minor");
    let patch: i64 = get_var("NVIM_VERSION_PATCH").parse().expect("patch");
    let prerelease_str = get_var("NVIM_VERSION_PRERELEASE");
    let prerelease_suffix = prerelease_str
        .split('"')
        .nth(1)
        .expect("quoted NVIM_VERSION_PRERELEASE");
    let prerelease = !prerelease_suffix.is_empty();
    let api_level: i64 = get_var("NVIM_API_LEVEL").parse().expect("api_level");
    let api_compatible: i64 = get_var("NVIM_API_LEVEL_COMPAT")
        .parse()
        .expect("api_compatible");
    let api_prerelease = get_var("NVIM_API_PRERELEASE") == "true";

    NvimVersion {
        major,
        minor,
        patch,
        prerelease,
        api_level,
        api_compatible,
        api_prerelease,
        build: format!("v{major}.{minor}.{patch}{prerelease_suffix}"),
    }
}

/// Reads the emulated Neovim version from `spec/version.txt`, its only definition: the API
/// metadata, `:version`, `has('nvim-X.Y.Z')` and the ShaDa header are all generated from it.
pub fn read_nvim_version(spec_root: &Path) -> (NvimVersion, PathBuf) {
    let path = spec_root.join("version.txt");
    let version = parse_version_from_cmake(
        &fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display())),
    );
    (version, path)
}

pub fn generate_api_metadata_from_spec(
    spec_root: &Path,
    exported_functions: &[ExportedFunction],
) -> (Vec<u8>, Vec<PathBuf>) {
    let ui_events_path = spec_root.join("api/ui_events.in.h");
    let ui_h_path = spec_root.join("api/ui.h");

    let ui_events = parse_ui_events(
        &fs::read_to_string(&ui_events_path)
            .unwrap_or_else(|e| panic!("read {}: {e}", ui_events_path.display())),
    );
    let ui_options = parse_ui_options(
        &fs::read_to_string(&ui_h_path)
            .unwrap_or_else(|e| panic!("read {}: {e}", ui_h_path.display())),
    );
    let (version, version_path) = read_nvim_version(spec_root);

    let bytes = encode_api_metadata(&version, exported_functions, &ui_events, &ui_options);
    (bytes, vec![ui_events_path, ui_h_path, version_path])
}

pub fn encode_api_metadata(
    version: &NvimVersion,
    functions: &[ExportedFunction],
    ui_events: &[ExportedUiEvent],
    ui_options: &[String],
) -> Vec<u8> {
    let mut enc = MsgpackEncoder::new();
    enc.map_len(6);

    // 1. version
    enc.str("version");
    enc.map_len(8);
    enc.str("major");
    enc.int(version.major);
    enc.str("minor");
    enc.int(version.minor);
    enc.str("patch");
    enc.int(version.patch);
    enc.str("prerelease");
    enc.bool(version.prerelease);
    enc.str("api_level");
    enc.int(version.api_level);
    enc.str("api_compatible");
    enc.int(version.api_compatible);
    enc.str("api_prerelease");
    enc.bool(version.api_prerelease);
    enc.str("build");
    enc.str(&version.build);

    // The keys of a function and of a UI event have the order of nvim's `--api-info`: it is the
    // order in which api_info() fills its dicts, so string() and keys() show it.
    // 2. functions
    enc.str("functions");
    enc.array_len(functions.len());
    for f in functions {
        let fields = if f.deprecated_since.is_some() { 6 } else { 5 };
        enc.map_len(fields);
        enc.str("since");
        enc.int(f.since);
        enc.str("name");
        enc.str(&f.name);
        enc.str("return_type");
        enc.str(&f.return_type);
        if let Some(dep) = f.deprecated_since {
            enc.str("deprecated_since");
            enc.int(dep);
        }
        enc.str("parameters");
        enc.array_len(f.parameters.len());
        for (ty, pname) in &f.parameters {
            enc.array_len(2);
            enc.str(ty);
            enc.str(pname);
        }
        enc.str("method");
        enc.bool(f.method);
    }

    // 3. ui_events
    enc.str("ui_events");
    enc.array_len(ui_events.len());
    for ev in ui_events {
        let fields = if ev.deprecated_since.is_some() { 4 } else { 3 };
        enc.map_len(fields);
        enc.str("parameters");
        enc.array_len(ev.parameters.len());
        for (ty, pname) in &ev.parameters {
            enc.array_len(2);
            enc.str(ty);
            enc.str(pname);
        }
        enc.str("since");
        enc.int(ev.since);
        enc.str("name");
        enc.str(&ev.name);
        if let Some(dep) = ev.deprecated_since {
            enc.str("deprecated_since");
            enc.int(dep);
        }
    }

    // 4. ui_options
    enc.str("ui_options");
    enc.array_len(ui_options.len());
    for opt in ui_options {
        enc.str(opt);
    }

    // 5. error_types
    enc.str("error_types");
    enc.map_len(2);
    enc.str("Exception");
    enc.map_len(1);
    enc.str("id");
    enc.int(0);
    enc.str("Validation");
    enc.map_len(1);
    enc.str("id");
    enc.int(1);

    // 6. types
    enc.str("types");
    enc.map_len(3);
    for (id, (name, prefix)) in [
        ("Buffer", "nvim_buf_"),
        ("Window", "nvim_win_"),
        ("Tabpage", "nvim_tabpage_"),
    ]
    .into_iter()
    .enumerate()
    {
        enc.str(name);
        enc.map_len(2);
        enc.str("id");
        enc.int(id as i64);
        enc.str("prefix");
        enc.str(prefix);
    }

    enc.buf
}

struct MsgpackEncoder {
    buf: Vec<u8>,
}

impl MsgpackEncoder {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(32 * 1024),
        }
    }

    fn bool(&mut self, v: bool) {
        self.buf.push(if v { 0xc3 } else { 0xc2 });
    }

    fn int(&mut self, v: i64) {
        if (0..=127).contains(&v) {
            self.buf.push(v as u8);
        } else if (-32..0).contains(&v) {
            self.buf.push(v as i8 as u8);
        } else if (0..=u8::MAX as i64).contains(&v) {
            self.buf.push(0xcc);
            self.buf.push(v as u8);
        } else if (0..=u16::MAX as i64).contains(&v) {
            self.buf.push(0xcd);
            self.buf.extend_from_slice(&(v as u16).to_be_bytes());
        } else if (0..=u32::MAX as i64).contains(&v) {
            self.buf.push(0xce);
            self.buf.extend_from_slice(&(v as u32).to_be_bytes());
        } else if (i8::MIN as i64..=i8::MAX as i64).contains(&v) {
            self.buf.push(0xd0);
            self.buf.push(v as i8 as u8);
        } else if (i16::MIN as i64..=i16::MAX as i64).contains(&v) {
            self.buf.push(0xd1);
            self.buf.extend_from_slice(&(v as i16).to_be_bytes());
        } else if (i32::MIN as i64..=i32::MAX as i64).contains(&v) {
            self.buf.push(0xd2);
            self.buf.extend_from_slice(&(v as i32).to_be_bytes());
        } else {
            self.buf.push(0xd3);
            self.buf.extend_from_slice(&v.to_be_bytes());
        }
    }

    fn str(&mut self, s: &str) {
        let len = s.len();
        if len <= 31 {
            self.buf.push(0xa0 | (len as u8));
        } else if len <= u8::MAX as usize {
            self.buf.push(0xd9);
            self.buf.push(len as u8);
        } else if len <= u16::MAX as usize {
            self.buf.push(0xda);
            self.buf.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            self.buf.push(0xdb);
            self.buf.extend_from_slice(&(len as u32).to_be_bytes());
        }
        self.buf.extend_from_slice(s.as_bytes());
    }

    fn array_len(&mut self, len: usize) {
        if len <= 15 {
            self.buf.push(0x90 | (len as u8));
        } else if len <= u16::MAX as usize {
            self.buf.push(0xdc);
            self.buf.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            self.buf.push(0xdd);
            self.buf.extend_from_slice(&(len as u32).to_be_bytes());
        }
    }

    fn map_len(&mut self, len: usize) {
        if len <= 15 {
            self.buf.push(0x80 | (len as u8));
        } else if len <= u16::MAX as usize {
            self.buf.push(0xde);
            self.buf.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            self.buf.push(0xdf);
            self.buf.extend_from_slice(&(len as u32).to_be_bytes());
        }
    }
}
