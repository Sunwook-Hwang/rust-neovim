//! Pure-Rust replacement for `upstream/neovim/src/gen/gen_ex_cmds.lua`.
//!
//! Parses `upstream/neovim/src/nvim/ex_cmds.lua` directly to produce
//! `CMDNAMES`, `CMDIDXS1`, `CMDIDXS2`, and `COMMAND_COUNT` in `OUT_DIR/ex_cmds_defs.rs`.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

use super::lua_value::{LuaParser, LuaValue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExCmdEntry {
    pub name: String,
    pub func: String,
    pub preview: Option<String>,
    pub argt: u32,
    pub addr: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExCmdsTable {
    pub entries: Vec<ExCmdEntry>,
    pub cmdidxs1: [u16; 26],
    pub cmdidxs2: [[u8; 26]; 26],
}

pub fn addr_type_value(name: &str) -> i32 {
    match name {
        "ADDR_LINES" => 0,
        "ADDR_WINDOWS" => 1,
        "ADDR_ARGUMENTS" => 2,
        "ADDR_LOADED_BUFFERS" => 3,
        "ADDR_BUFFERS" => 4,
        "ADDR_TABS" => 5,
        "ADDR_TABS_RELATIVE" => 6,
        "ADDR_QUICKFIX_VALID" => 7,
        "ADDR_QUICKFIX" => 8,
        "ADDR_UNSIGNED" => 9,
        "ADDR_OTHER" => 10,
        "ADDR_NONE" => 11,
        other => panic!("unknown cmd_addr_T: {other}"),
    }
}

fn map_ex_func(func: &str) -> &str {
    // Map the 3 spell commands redirected via #define in ex_docmd.c.
    match func {
        "ex_spellrepall" => "reovim_spell_repall_direct",
        "ex_spellinfo" => "reovim_spell_info_direct",
        "ex_spelldump" => "reovim_spell_ex_dump_direct",
        other => other,
    }
}

fn eval_flag_expr(val: &LuaValue, flags: &BTreeMap<String, u32>) -> u32 {
    match val {
        LuaValue::Int(n) => u32::try_from(*n).expect("u32 flag"),
        LuaValue::Ident(name) => *flags
            .get(name)
            .unwrap_or_else(|| panic!("unknown ex_cmds flag {name}")),
        LuaValue::Call(func, args) if func == "bit.bor" => args
            .iter()
            .fold(0u32, |acc, arg| acc | eval_flag_expr(arg, flags)),
        other => panic!("unexpected ex_cmds flag expression: {other:?}"),
    }
}

/// Parses `upstream/neovim/src/nvim/ex_cmds.lua` and computes the exact
/// `cmdnames[]`, `cmdidxs1[26]`, and `cmdidxs2[26][26]` tables.
pub fn parse_ex_cmds_lua(src: &str) -> ExCmdsTable {
    let cmds_marker = "M.cmds = ";
    let cmds_pos = src.find(cmds_marker).expect("M.cmds in ex_cmds.lua");

    // 1. Parse top-level `local <FLAG> = <expr>` definitions before `M.cmds = `.
    let mut flag_defs: BTreeMap<String, u32> = BTreeMap::new();
    for raw_line in src[..cmds_pos].lines() {
        let line = raw_line.trim();
        let Some(rest) = line.strip_prefix("local ") else {
            continue;
        };
        let Some((lhs, rhs)) = rest.split_once('=') else {
            continue;
        };
        let name = lhs.trim();
        if name == "M"
            || !name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b == b'_' || b.is_ascii_digit())
        {
            continue;
        }
        let mut p = LuaParser::new(rhs);
        let val = p.parse_value();
        let bits = eval_flag_expr(&val, &flag_defs);
        flag_defs.insert(name.to_owned(), bits);
    }

    let flag_range = flag_defs["RANGE"];
    let flag_dflall = flag_defs["DFLALL"];
    let flag_preview = flag_defs["PREVIEW"];

    // 2. Parse `M.cmds = { ... }`.
    let mut parser = LuaParser::new_at(src, cmds_pos + cmds_marker.len());
    let cmds_table = parser.parse_table();

    let mut entries = Vec::with_capacity(cmds_table.list.len());
    let mut alpha_cmds: Vec<String> = Vec::new();

    for item in cmds_table.list {
        let LuaValue::Table(cmd) = item else {
            panic!("expected command table in M.cmds");
        };
        let name = cmd.get_str("command").expect("command name");
        let addr_str = cmd.get_str("addr_type").expect("addr_type");
        let raw_func = cmd.get_str("func").expect("func");
        let preview = cmd.get_str("preview_func");
        let argt = eval_flag_expr(cmd.get("flags").expect("flags"), &flag_defs);

        // Enforce the exact invariants checked by gen_ex_cmds.lua.
        if (argt & flag_range) == flag_range {
            assert!(
                addr_str != "ADDR_NONE",
                "ex_cmds.lua:{name}: Using RANGE with ADDR_NONE"
            );
        } else {
            assert!(
                addr_str == "ADDR_NONE",
                "ex_cmds.lua:{name}: Missing ADDR_NONE"
            );
        }
        if (argt & flag_dflall) == flag_dflall {
            assert!(
                addr_str != "ADDR_OTHER" && addr_str != "ADDR_NONE",
                "ex_cmds.lua:{name}: Misplaced DFLALL"
            );
        }
        if (argt & flag_preview) == flag_preview {
            assert!(
                preview.is_some(),
                "ex_cmds.lua:{name}: Missing preview_func"
            );
        }

        if name.as_bytes().first().is_some_and(u8::is_ascii_lowercase) {
            alpha_cmds.push(name.clone());
        }

        entries.push(ExCmdEntry {
            name,
            func: map_ex_func(&raw_func).to_owned(),
            preview,
            argt,
            addr: addr_type_value(&addr_str),
        });
    }

    // 3. Compute cmdidxs1[26] and cmdidxs2[26][26] (gen_ex_cmds.lua lines 149-179).
    let mut cmdidxs1 = [0u16; 26];
    let mut raw_idx2 = [[None::<u16>; 26]; 26];
    for (idx, cmd) in alpha_cmds.iter().enumerate().rev() {
        let bytes = cmd.as_bytes();
        let c1 = (bytes[0] - b'a') as usize;
        cmdidxs1[c1] = u16::try_from(idx).expect("cmdidx fits u16");
        if bytes.len() >= 2 && bytes[1].is_ascii_lowercase() {
            let c2 = (bytes[1] - b'a') as usize;
            raw_idx2[c1][c2] = Some(u16::try_from(idx).expect("cmdidx fits u16"));
        }
    }
    let mut cmdidxs2 = [[0u8; 26]; 26];
    for c1 in 0..26 {
        for c2 in 0..26 {
            if let Some(pos) = raw_idx2[c1][c2] {
                cmdidxs2[c1][c2] =
                    u8::try_from(pos - cmdidxs1[c1]).expect("cmdidxs2 relative offset fits u8");
            }
        }
    }

    ExCmdsTable {
        entries,
        cmdidxs1,
        cmdidxs2,
    }
}

pub fn append_steel_commands(entries: &mut Vec<ExCmdEntry>) {
    if cfg!(feature = "steel") {
        use super::steel_overlay::EX_COMMANDS;

        for (name, lua_name, handler) in EX_COMMANDS {
            let template = entries.iter().find(|entry| entry.name == lua_name).unwrap();
            entries.push(ExCmdEntry {
                name: name.into(),
                func: handler.into(),
                preview: None,
                argt: template.argt,
                addr: template.addr,
            });
        }
    }
}

fn escape_rust_cstr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// Renders `OUT_DIR/ex_cmds_defs.rs` from a parsed `ExCmdsTable`.
#[allow(dead_code)]
pub fn render_ex_cmds_rs(table: &ExCmdsTable) -> String {
    render_ex_cmds_rs_with_resolver(table, &super::symbol_resolver::DirectSymbolIndex::empty())
}

/// Renders `OUT_DIR/ex_cmds_defs.rs`, emitting direct `use crate::...;` imports
/// for every command/preview handler found in `resolver` instead of `extern "C-unwind"`.
pub fn render_ex_cmds_rs_with_resolver(
    table: &ExCmdsTable,
    resolver: &super::symbol_resolver::DirectSymbolIndex,
) -> String {
    let command_count = table.entries.len();
    let mut funcs = BTreeSet::new();
    let mut pfuncs = BTreeSet::new();
    for e in &table.entries {
        funcs.insert(e.func.as_str());
        if let Some(pf) = &e.preview {
            pfuncs.insert(pf.as_str());
        }
    }

    let mut direct_uses = BTreeSet::new();
    let mut extern_funcs = Vec::new();
    let mut extern_pfuncs = Vec::new();
    for f in &funcs {
        if super::steel_overlay::EX_COMMANDS
            .iter()
            .any(|entry| entry.2 == *f)
        {
            direct_uses.insert(format!("use crate::steel::commands::{f};"));
        } else if let Some(sym) = resolver.resolve_any_fn(f) {
            direct_uses.insert(sym.use_stmt(f));
        } else {
            extern_funcs.push(*f);
        }
    }
    for pf in &pfuncs {
        if let Some(sym) = resolver.resolve_any_fn(pf) {
            direct_uses.insert(sym.use_stmt(pf));
        } else {
            extern_pfuncs.push(*pf);
        }
    }

    let mut code = super::symbol_resolver::render_sorted_uses(&direct_uses);
    if !extern_funcs.is_empty() || !extern_pfuncs.is_empty() {
        code.push_str("#[allow(clashing_extern_declarations)]\nunsafe extern \"C-unwind\" {\n");
        for f in &extern_funcs {
            writeln!(code, "    fn {f}(eap: *mut core::ffi::c_void);").unwrap();
        }
        for pf in &extern_pfuncs {
            writeln!(
                code,
                "    fn {pf}(eap: *mut core::ffi::c_void, ns: i32, bufnr: i32) -> i32;"
            )
            .unwrap();
        }
        code.push_str("}\n");
    }
    writeln!(code, "pub const COMMAND_COUNT: i32 = {command_count};").unwrap();
    writeln!(
        code,
        "pub static CMDNAMES: SyncCmdDefs<{command_count}> = SyncCmdDefs(["
    )
    .unwrap();
    for e in &table.entries {
        let escaped = escape_rust_cstr(&e.name);
        let prev = match &e.preview {
            Some(pf) => format!("{pf} as *const core::ffi::c_void"),
            None => "core::ptr::null()".to_owned(),
        };
        writeln!(
            code,
            "    crate::command::lookup::Definition {{ name: c\"{escaped}\".as_ptr().cast::<u8>().cast_mut(), function: {} as *const core::ffi::c_void, preview: {prev}, flags: {}u32, address: {} }},",
            e.func, e.argt, e.addr
        )
        .unwrap();
    }
    code.push_str("]);\n");
    write!(code, "pub static CMDIDXS1: [u16; 26] = [").unwrap();
    for v in &table.cmdidxs1 {
        write!(code, "{v}, ").unwrap();
    }
    code.push_str("];\n");
    code.push_str("pub static CMDIDXS2: [[u8; 26]; 26] = [\n");
    for row in &table.cmdidxs2 {
        code.push_str("    [");
        for v in row {
            write!(code, "{v}, ").unwrap();
        }
        code.push_str("],\n");
    }
    code.push_str("];\n");
    code
}
