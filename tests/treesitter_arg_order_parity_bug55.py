#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for Bug #55:
`vim._create_ts_querycursor` (and sibling `treesitter.rs` Lua entry points) must
validate arguments in strict left-to-right (1, 2, 3, ...) order, matching upstream
Neovim 0.12.6. Also parses with an old tree of another language.
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import wrong_rows

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def find_parser_rtp() -> Path | None:
    candidates = [
        ROOT / "build/deps/usr/lib/nvim",
        ROOT / "build/deps-0.12.6/usr/lib/nvim",
        ROOT / "build/reovim/lib/nvim",
        ROOT / "build/reovim-verify/lib/nvim",
        ORACLE.parent.parent / "lib/nvim",
    ]
    for c in candidates:
        if (c / "parser").is_dir():
            return c
    return None


PROBE = r"""
local ts = vim.treesitter
ts.language.add("lua")
local q = vim._ts_parse_query("lua", "(identifier) @id")
local parser = vim._create_ts_parser("lua")
local tree = parser:parse(nil, "local x = 1\n")
local root = tree:root()

local function check_err(fn, ...)
  local ok, err = pcall(fn, ...)
  return { ok = ok, err = tostring(err) }
end

local out = {}

-- 1. Bug #55 exact repro: bad arg #1 must fail before arg #2 and arg #3 opts validation
out.qc_bad_arg1_empty_opts = check_err(vim._create_ts_querycursor, "not_a_node", q, {})
out.qc_bad_all_args = check_err(vim._create_ts_querycursor, "not_a_node", "not_a_query", "not_a_table")
out.qc_bad_arg2 = check_err(vim._create_ts_querycursor, root, "not_a_query", {})
out.qc_bad_arg3_type = check_err(vim._create_ts_querycursor, root, q, "not_a_table")
out.qc_bad_arg3_empty = check_err(vim._create_ts_querycursor, root, q, {})

-- 2. Valid querycursor with full opts table works and yields matches
do
  local cursor = vim._create_ts_querycursor(root, q, {
    start_row = 0,
    start_col = 0,
    end_row = 1,
    end_col = 0,
  })
  local cap, node = cursor:next_capture()
  out.qc_valid = {
    ok = cap ~= nil and node ~= nil,
    cap = cap,
    node_type = node and node:type() or nil,
  }
end

-- 3. Sibling treesitter.rs entry points argument order parity
out.parser_set_ranges_bad1 = check_err(parser.set_included_ranges, "not_a_parser", "not_a_table")
out.parser_set_ranges_bad2 = check_err(parser.set_included_ranges, parser, "not_a_table")
out.parser_set_logger_bad1 = check_err(parser.set_logger, "not_a_parser", "x", "y", "z")
out.parser_set_logger_bad2 = check_err(parser.set_logger, parser, "x", "y", "z")
out.parser_set_logger_bad3 = check_err(parser.set_logger, parser, true, "y", "z")
out.parser_set_logger_bad4 = check_err(parser.set_logger, parser, true, true, "z")
out.query_disable_cap_bad1 = check_err(q.disable_capture, "not_a_query", 123)
out.query_disable_pat_bad1 = check_err(q.disable_pattern, "not_a_query", "not_int")
out.node_field_bad1 = check_err(root.field, "not_a_node", 123)
out.node_equal_bad1 = check_err(root.equal, "not_a_node", "not_a_node2")
out.node_equal_bad2 = check_err(root.equal, root, "not_a_node2")
out.node_cwd_bad1 = check_err(root.child_with_descendant, "not_a_node", "not_a_node2")
out.node_cwd_bad2 = check_err(root.child_with_descendant, root, "not_a_node2")

-- 4. An old tree of another language: nvim reads its numbers with the tables of the parser's language.
-- Where that does no harm there (pairs and texts tried on nvim), the tree is that of a parse without an
-- old tree, and all of both texts has changed. Here it is always so.
do
  local text = {
    lua = "\n\nlocal x = 1\nprint(x)\n",
    c = "int x = 1;\nint y;\n\n",
    md = "# a\n\ntext\n",
    empty = "",
  }
  local function parse(old_lang, old_text, lang, new_text)
    local old = vim._create_ts_parser(old_lang):parse(nil, text[old_text], true)
    local p = vim._create_ts_parser(lang)
    local fresh = p:parse(nil, text[new_text], true):root():sexpr()
    local tree, changed = p:parse(old, text[new_text], true)
    return { same = tree:root():sexpr() == fresh, changed = changed }
  end
  local harmless = {
    { "lua", "lua", "vim" }, { "vim", "lua", "lua" }, { "query", "lua", "lua" },
    { "vim", "md", "lua" }, { "c", "md", "vim" }, { "vim", "lua", "c" },
  }
  for _, l in ipairs({ "vim", "query", "c", "markdown" }) do
    ts.language.add(l)
  end
  for _, case in ipairs(harmless) do
    for _, new_text in ipairs({ "lua", "c", "empty" }) do
      local name = table.concat({ "other_language", case[1], case[2], case[3], new_text }, "_")
      out[name] = parse(case[1], case[2], case[3], new_text)
    end
  end
  if vim.env.ALL_LANGUAGES then
    local langs = { "lua", "vim", "query", "c", "markdown" }
    out.other_language_wrong = {}
    for _, a in ipairs(langs) do
      for _, b in ipairs(langs) do
        for old_text in pairs(text) do
          for new_text in pairs(text) do
            if a ~= b and not parse(a, old_text, b, new_text).same then
              table.insert(out.other_language_wrong, table.concat({ a, old_text, b, new_text }, " "))
            end
          end
        end
      end
    end
  end
end

local f = assert(io.open(vim.env.OUT_JSON, "w"))
f:write(vim.json.encode(out))
f:close()
"""


def run_probe(binary: Path, is_rvim: bool, rtp: Path | None) -> dict:
    with tempfile.TemporaryDirectory() as td:
        out_json = Path(td) / "out.json"
        script = Path(td) / "probe.lua"
        script.write_text(PROBE)
        env = editor_env(binary)
        env["OUT_JSON"] = str(out_json)
        if is_rvim:
            env["VIMRUNTIME"] = str(ROOT / "runtime")
            env["ALL_LANGUAGES"] = "1"
        cmd = [str(binary), "--headless", "--clean"]
        if rtp is not None:
            cmd += ["--cmd", f"set rtp+={rtp}"]
        cmd += ["-l", str(script)]
        res = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=15)
        if res.returncode != 0:
            raise RuntimeError(
                f"{binary} failed rc={res.returncode}\nstdout:\n{res.stdout}\nstderr:\n{res.stderr}"
            )
        return json.loads(out_json.read_text())


def main() -> int:
    cand = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "build/reovim-verify/bin/nvim"
    if not cand.is_absolute():
        cand = ROOT / cand
    if not cand.exists():
        print(f"ERROR: candidate binary not found: {cand}", file=sys.stderr)
        return 2
    rtp = find_parser_rtp()
    rvim_out = run_probe(cand, is_rvim=True, rtp=rtp)

    # Always assert core Bug #55 contract even if oracle is absent.
    if not rvim_out["qc_valid"]["ok"]:
        print(f"FAIL: qc_valid failed: {rvim_out['qc_valid']}", file=sys.stderr)
        return 1
    if rvim_out["other_language_wrong"]:
        print(
            f"FAIL: parts of an old tree of another language were used: {rvim_out['other_language_wrong']}",
            file=sys.stderr,
        )
        return 1
    if "bad argument #1" not in rvim_out["qc_bad_arg1_empty_opts"]["err"]:
        print(
            f"FAIL: Bug #55 reproduced — expected bad argument #1, got: {rvim_out['qc_bad_arg1_empty_opts']}",
            file=sys.stderr,
        )
        return 1

    if ORACLE.exists():
        oracle_out = run_probe(ORACLE, is_rvim=False, rtp=rtp)
        keys = sorted(oracle_out)
        want, got = ([json.dumps(out.get(key), sort_keys=True) for key in keys] for out in (oracle_out, rvim_out))
        # What such numbers mean in the tables of the other language is what lies there in the memory.
        other = {row for row, key in enumerate(keys) if key.startswith("other_language_")}
        why = "nvim reads the numbers of an old tree with the tables of another language"
        wrong = wrong_rows("treesitter_arg_order_parity_bug55", want, got, why, chance=other)
        mismatches = [(keys[row], want[row], got[row]) for row in wrong]
        if mismatches:
            for key, exp, got in mismatches:
                print(f"MISMATCH {key}:\n  oracle: {exp}\n  rvim:   {got}", file=sys.stderr)
            return 1
        print(f"PASS treesitter_arg_order_parity_bug55 ({len(oracle_out)}/{len(oracle_out)} exact parity vs nvim 0.12.6)")
    else:
        print("PASS treesitter_arg_order_parity_bug55 (standalone; oracle not present)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
