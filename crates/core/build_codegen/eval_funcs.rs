//! Pure-Rust replacement for Neovim's `src/gen/gen_eval.lua`.
//!
//! Parses `spec/eval.lua` via `lua_value`, merges `eval`-exposed
//! API functions from `api_dispatch::ApiDispatchModel`, computes `hashy` ordering and
//! lookup range tables, and renders `eval_funcs.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::api_dispatch::ApiFunction;
use super::hashy::hashy_order;
use super::lua_value::{LuaParser, LuaValue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvalFuncData {
    Null,
    Float(String),
    Api(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalFuncEntry {
    pub name: String,
    pub min_args: String,
    pub max_args: String,
    pub base: String,
    pub fast: bool,
    pub function: String,
    pub data: EvalFuncData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalFuncsTable {
    pub entries: Vec<EvalFuncEntry>,
    pub positions: Vec<u8>,
    pub ranges: Vec<(usize, usize, u16, u16)>,
}

/// Checks if `name` matches Lua's `__%d*$` suffix (excluded from `functions[]` by `gen_eval.lua`).
fn has_internal_dunder_suffix(name: &str) -> bool {
    let bytes = name.as_bytes();
    let mut i = bytes.len();
    while i > 0 && bytes[i - 1].is_ascii_digit() {
        i -= 1;
    }
    i >= 2 && bytes[i - 2] == b'_' && bytes[i - 1] == b'_'
}

/// Parses `eval.lua` and merges `eval`-exposed API functions to build the exact
/// `EvalFuncsTable` matching `gen_eval.lua`.
pub fn build_eval_funcs_table(eval_lua_src: &str, api_functions: &[ApiFunction]) -> EvalFuncsTable {
    let marker = "M.funcs = {";
    let start = eval_lua_src.find(marker).expect("M.funcs = { in eval.lua") + "M.funcs = ".len();
    let mut parser = LuaParser::new_at(eval_lua_src, start);
    let funcs_tbl = parser.parse_table();

    let mut defs: BTreeMap<String, EvalFuncEntry> = BTreeMap::new();
    for (name, val) in funcs_tbl.map {
        let LuaValue::Table(tbl) = val else {
            panic!("eval.lua entry {name:?} is not a table");
        };
        let (min_args, max_args) = match tbl.get("args") {
            None => ("0".to_owned(), "0".to_owned()),
            Some(LuaValue::Int(n)) => (n.to_string(), n.to_string()),
            Some(LuaValue::Table(args_tbl)) => {
                let min = match args_tbl.list.first() {
                    Some(LuaValue::Int(n)) => n.to_string(),
                    None => "0".to_owned(),
                    other => panic!("unexpected args[1] for {name}: {other:?}"),
                };
                let max = match args_tbl.list.get(1) {
                    Some(LuaValue::Int(n)) => n.to_string(),
                    None => "MAX_FUNC_ARGS".to_owned(),
                    other => panic!("unexpected args[2] for {name}: {other:?}"),
                };
                (min, max)
            }
            other => panic!("unexpected args for {name}: {other:?}"),
        };
        let base = match tbl.get("base") {
            None => "0".to_owned(), // BASE_NONE
            Some(LuaValue::Int(n)) => n.to_string(),
            Some(LuaValue::Str(b)) if b == b"BASE_LAST" => "u8::MAX".to_owned(),
            other => panic!("unexpected base for {name}: {other:?}"),
        };
        let fast = tbl.get_bool("fast").unwrap_or(false);
        let (function, data) = if let Some(ff) = tbl.get_str("float_func") {
            ("float_op_wrapper".to_owned(), EvalFuncData::Float(ff))
        } else {
            let func = tbl.get_str("func").unwrap_or_else(|| format!("f_{name}"));
            (func, EvalFuncData::Null)
        };
        defs.insert(
            name.clone(),
            EvalFuncEntry {
                name,
                min_args,
                max_args,
                base,
                fast,
                function,
                data,
            },
        );
    }

    // Merge API functions with `eval == true` (exact match to gen_eval.lua lines 64-73).
    for af in api_functions {
        if af.eval {
            let handler_id = af
                .handler_id
                .unwrap_or_else(|| panic!("eval API function {} missing handler_id", af.name));
            let nargs = af.parameters.len().to_string();
            defs.insert(
                af.name.clone(),
                EvalFuncEntry {
                    name: af.name.clone(),
                    min_args: nargs.clone(),
                    max_args: nargs,
                    base: "0".to_owned(),
                    fast: false,
                    function: "api_wrapper".to_owned(),
                    data: EvalFuncData::Api(handler_id),
                },
            );
        }
    }

    table_from_defs(defs)
}

pub fn table_from_defs(mut defs: BTreeMap<String, EvalFuncEntry>) -> EvalFuncsTable {
    let mut func_names: Vec<String> = defs
        .keys()
        .filter(|name| !has_internal_dunder_suffix(name))
        .cloned()
        .collect();
    func_names.sort();

    let (neworder, ph) = hashy_order(&func_names);

    let mut positions = vec![255u8; ph.maxlen + 1];
    for (&len, (best_pos, _)) in &ph.buckets {
        positions[len] = u8::try_from(*best_pos).expect("eval pos u8");
    }

    let mut range_map: BTreeMap<(usize, usize), (u16, u16)> = BTreeMap::new();
    for (idx, name) in neworder.iter().enumerate() {
        let len = name.len();
        let pos = ph.buckets[&len].0;
        let key = name.as_bytes()[pos] as usize;
        let idx_u16 = u16::try_from(idx).expect("eval func index u16");
        range_map
            .entry((len, key))
            .and_modify(|(_, hi)| {
                assert_eq!(*hi, idx_u16, "builtin bucket must be contiguous");
                *hi = idx_u16 + 1;
            })
            .or_insert((idx_u16, idx_u16 + 1));
    }

    let ranges: Vec<(usize, usize, u16, u16)> = range_map
        .into_iter()
        .map(|((len, key), (lo, hi))| (len, key, lo, hi))
        .collect();

    let entries = neworder
        .into_iter()
        .map(|name| defs.remove(&name).expect("func def"))
        .collect();

    EvalFuncsTable {
        entries,
        positions,
        ranges,
    }
}

#[allow(dead_code)]
pub fn render_eval_funcs_rs(table: &EvalFuncsTable) -> String {
    render_eval_funcs_rs_with_resolver(table, &super::symbol_resolver::DirectSymbolIndex::empty())
}

pub fn render_eval_funcs_rs_with_resolver(
    table: &EvalFuncsTable,
    resolver: &super::symbol_resolver::DirectSymbolIndex,
) -> String {
    let mut direct_uses = BTreeSet::new();
    let mut extern_fns = Vec::new();
    let mut extern_floats = Vec::new();
    let mut declared = BTreeSet::new();
    for entry in &table.entries {
        if declared.insert(entry.function.clone()) {
            if let Some(sym) = resolver.resolve_fn_with_sig(
                &entry.function,
                "C",
                &["*mut Value", "*mut Value", "Data"],
                "()",
            ) {
                direct_uses.insert(sym.use_stmt(&entry.function));
            } else {
                extern_fns.push(entry.function.as_str());
            }
        }
        if let EvalFuncData::Float(f) = &entry.data
            && declared.insert(f.clone())
        {
            extern_floats.push(f.as_str());
        }
    }

    let mut code = super::symbol_resolver::render_sorted_uses(&direct_uses);
    code.push_str("#[allow(clashing_extern_declarations)]\nunsafe extern \"C\" {\n");
    for f in &extern_fns {
        writeln!(
            code,
            "    fn {f}(args: *mut Value, ret: *mut Value, data: Data);"
        )
        .unwrap();
    }
    for f in &extern_floats {
        writeln!(code, "    fn {f}(x: f64) -> f64;").unwrap();
    }
    code.push_str("    static method_handlers: [RequestHandler; 0];\n}\n");
    writeln!(
        code,
        "pub(super) static FUNCTIONS: Functions<{}> = Functions([",
        table.entries.len() + 1
    )
    .unwrap();
    for entry in &table.entries {
        let data = match &entry.data {
            EvalFuncData::Null => "NULL_DATA".to_owned(),
            EvalFuncData::Float(f) => format!("Data {{ float_func: {f} }}"),
            EvalFuncData::Api(i) => format!("api({i})"),
        };
        writeln!(
            code,
            "    def(c\"{}\", {}, {}, {}, {}, {}, {data}),",
            entry.name, entry.min_args, entry.max_args, entry.base, entry.fast, entry.function
        )
        .unwrap();
    }
    code.push_str("    SENTINEL,\n]);\n");
    let rows = table.positions.len();
    writeln!(
        code,
        "static POSITIONS: [u8; {rows}] = {:?};",
        table.positions
    )
    .unwrap();
    writeln!(code, "static RANGES: [[[u16; 2]; 256]; {rows}] = {{").unwrap();
    writeln!(code, "    let mut r = [[[0; 2]; 256]; {rows}];").unwrap();
    for &(length, key, low, high) in &table.ranges {
        writeln!(code, "    r[{length}][{key}] = [{low}, {high}];").unwrap();
    }
    code.push_str("    r\n};\n");
    code
}

/// The variant of `Function` for `entry`: `f_win_getid` is `WinGetid`, and a function of the
/// maths library or of the API is its own variant, not that of the one C function they shared.
fn variant(entry: &EvalFuncEntry) -> String {
    let name = match &entry.data {
        EvalFuncData::Null => entry.function.strip_prefix("f_").expect("f_ function"),
        EvalFuncData::Float(name) => name,
        EvalFuncData::Api(index) => return format!("Api({index})"),
    };
    name.split('_')
        .flat_map(|word| {
            let mut letters = word.chars();
            letters
                .next()
                .map(|first| first.to_ascii_uppercase())
                .into_iter()
                .chain(letters)
        })
        .collect()
}

pub fn render_builtin_definitions_rs(table: &EvalFuncsTable) -> String {
    let variants: Vec<String> = table.entries.iter().map(variant).collect();
    let mut code = String::from(
        "/// The function behind a builtin; some names share one.\n\
         #[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Function {\n    \
         /// An API function, by its place among the RPC methods.\n    Api(u16),\n",
    );
    let names: BTreeSet<&str> = variants
        .iter()
        .map(String::as_str)
        .filter(|name| !name.starts_with("Api("))
        .collect();
    for name in names {
        writeln!(code, "    {name},").unwrap();
    }
    writeln!(
        code,
        "}}\n/// The number of builtin functions.\npub const COUNT: usize = {};\n\
         /// The builtin functions, in the order `find` needs.\n\
         pub static DEFINITIONS: [Definition; COUNT] = [",
        table.entries.len()
    )
    .unwrap();
    for (entry, variant) in table.entries.iter().zip(&variants) {
        writeln!(
            code,
            "    Definition {{ name: c\"{}\", min: {}, max: {}, base: {}, fast: {}, function: Function::{variant} }},",
            entry.name, entry.min_args, entry.max_args, entry.base, entry.fast
        )
        .unwrap();
    }
    code.push_str("];\n");
    let rows = table.positions.len();
    writeln!(
        code,
        "static POSITIONS: [u8; {rows}] = {:?};",
        table.positions
    )
    .unwrap();
    writeln!(code, "static RANGES: [[[u16; 2]; 256]; {rows}] = {{").unwrap();
    writeln!(code, "    let mut r = [[[0; 2]; 256]; {rows}];").unwrap();
    for &(length, key, low, high) in &table.ranges {
        writeln!(code, "    r[{length}][{key}] = [{low}, {high}];").unwrap();
    }
    code.push_str("    r\n};\n");
    code
}
