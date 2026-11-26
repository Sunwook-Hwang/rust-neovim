//! rvi-only Vimscript bindings. Keep the original Ex IDs pinned to upstream.
pub const EX_COMMANDS: [(&str, &str, &str); 3] = [
    ("steel", "lua", "ex_steel"),
    ("steeldo", "luado", "ex_steeldo"),
    ("steelfile", "luafile", "ex_steelfile"),
];

pub const EVAL_HANDLER: &str = "f_steeleval";
