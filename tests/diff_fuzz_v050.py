#!/usr/bin/env python3
"""Seed-based differential fuzzer for v0.5.0: rvim vs pinned nvim 0.12.6.

Compares 5 domains (1,500 deterministic seeds by default: 300 per domain):
  1. complete  - ins-completion (<C-n>/<C-p>) with Hangul/CJK/emoji/combining/iskeyword/ic/scs
  2. eval      - Vimscript/Lua-bridge eval builtins with Hangul/CJK/emoji, byteidx/charidx, nested substitute
  3. syntax    - syn keyword/match/region/contains, synID/synIDattr, matchaddpos, extmarks+edit+undo/redo
  4. regex     - magic/nomagic/ic/scs matrix, Hangul/CJK/emoji, :s/pat/\\=nested_expr/g, lookaround, backrefs
  5. memline   - random edit/replace/delete-all/undo/redo + extmarks + line2byte + on_bytes trace on UTF-8/emoji

Usage:
  python3 tests/diff_fuzz_v050.py [rvi_bin] [--seeds-per-domain 300] [--domains all]
  python3 tests/diff_fuzz_v050.py [rvi_bin] --domains regex --seed-start 42 --seeds-per-domain 1
"""
from __future__ import annotations

import argparse
import json
import random
import subprocess
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_ORACLE = pinned_nvim()
ALL_DOMAINS = ("complete", "eval", "syntax", "regex", "memline")


def lua_str(s: str) -> str:
    return json.dumps(s, ensure_ascii=False)


def lua_list(items: list[str]) -> str:
    return "{" + ", ".join(lua_str(x) for x in items) + "}"


def gen_complete_case(seed: int) -> str:
    rng = random.Random(seed ^ 0x1000_0001)
    vocab_pool = [
        "alpha", "AlphaBeta", "alpha_123", "beta-gamma", "fooBar", "foo_bar",
        "한글단어", "한글테스트", "가나다_123", "日本語単語", "日本語_関数", "中文测试",
        "café", "naïve", "e\u0301clair", "o\u0308l", "🚀launch", "🔥_hot",
        "prefix_a", "prefix_한글", "prefix-dash", "x1", "x2", "zz_end",
    ]
    n_lines = rng.randint(2, 6)
    buf_lines = []
    for _ in range(n_lines):
        words = [rng.choice(vocab_pool) for _ in range(rng.randint(3, 8))]
        buf_lines.append(" ".join(words))
    prefixes = ["", "a", "al", "Al", "foo", "한", "가", "日", "中", "e", "pre", "beta-", "x", "zz"]
    prefix = rng.choice(prefixes)
    ic = rng.choice(["true", "false"])
    sc = rng.choice(["true", "false"])
    completeopt = rng.choice(["menuone,noselect", "menu,noselect"])
    direction = rng.choice(["<C-n>", "<C-p>"])
    dash_kw = "vim.cmd('setlocal iskeyword+=-')" if (seed % 4 == 0) else "vim.cmd('setlocal iskeyword&')"
    return (
        f"local b2 = api.nvim_create_buf(true, false)\n"
        f"api.nvim_buf_set_lines(b2, 0, -1, false, {lua_list(buf_lines)})\n"
        f"{dash_kw}\n"
        f"vim.o.complete = '.,w,b'\n"
        f"vim.o.completeopt = {lua_str(completeopt)}\n"
        f"vim.o.ignorecase = {ic}\n"
        f"vim.o.smartcase = {sc}\n"
        f"api.nvim_buf_set_lines(0, 0, -1, false, {{''}})\n"
        f"api.nvim_feedkeys(vim.keycode('i' .. {lua_str(prefix)} .. {lua_str(direction)} .. '<F2><Esc>'), 'xt', false)\n"
        f"local res = {{ matches = _G._fz_comp_last or {{}}, line = api.nvim_buf_get_lines(0, 0, 1, false)[1] }}\n"
        f"api.nvim_buf_delete(b2, {{ force = true }})\n"
        f"return res\n"
    )


def gen_eval_case(seed: int) -> str:
    rng = random.Random(seed ^ 0x2000_0002)
    samples = [
        "hello world 123",
        "  foo\tbar  baz ",
        "한글abc日本語123中文",
        "🚀launch🔥test👨‍👩‍👧end",
        "a,b,,c,d",
        "AbCdEfGh_Éé",
        "e\u0301x\u0300y\u0308z",
        "",
        "007_bond_한글",
    ]
    s = rng.choice(samples)
    kind = seed % 8
    if kind == 0:
        start = rng.randint(-3, 6)
        length = rng.randint(-1, 6)
        return (
            f"local s = {lua_str(s)}\n"
            f"return {{ fn.strchars(s), fn.strchars(s, 1), fn.strwidth(s), fn.strdisplaywidth(s), "
            f"fn.strcharpart(s, {start}, {length}), fn.slice(s, {start}, {start + max(length, 0)}) }}\n"
        )
    if kind == 1:
        sep = rng.choice([",", "\\s\\+", "a", ""])
        keep = rng.choice([0, 1])
        return (
            f"local parts = fn.split({lua_str(s)}, {lua_str(sep)}, {keep})\n"
            f"return {{ parts, fn.join(parts, '|'), #parts }}\n"
        )
    if kind == 2:
        nums = [rng.randint(-50, 50) for _ in range(rng.randint(1, 10))]
        expr = f"uniq(sort({json.dumps(nums)}, 'n'))"
        return f"return {{ fn.eval({lua_str(expr)}), fn.eval('reverse(copy(' .. {lua_str(json.dumps(nums))} .. '))') }}\n"
    if kind == 3:
        fmt = rng.choice(["%05d:%-6s", "%x|%X|%o", "%.2f|%g", "%s_%d"])
        n = rng.randint(-999, 9999)
        if "f" in fmt:
            val = round(rng.uniform(-100.0, 100.0), 3)
            return f"return fn.printf({lua_str(fmt)}, {val}, {val})\n"
        if fmt.startswith("%05d"):
            return f"return fn.printf({lua_str(fmt)}, {n}, {lua_str(s[:6])})\n"
        if fmt.startswith("%x"):
            u = abs(n)
            return f"return fn.printf({lua_str(fmt)}, {u}, {u}, {u})\n"
        return f"return fn.printf({lua_str(fmt)}, {lua_str(s[:6])}, {n})\n"
    if kind == 4:
        pats = [r"\d\+", r"\a\+", r"\v[a-z]+", r"\v\w+", r"[가-힣]\+", r"foo\|bar", r"🚀\|🔥"]
        pat = rng.choice(pats)
        sub = rng.choice(["[&]", "\\0!", "X", ""])
        flags = rng.choice(["", "g", "gi"])
        return (
            f"local s = {lua_str(s)}\n"
            f"return {{ fn.match(s, {lua_str(pat)}), fn.matchend(s, {lua_str(pat)}), "
            f"fn.matchstrpos(s, {lua_str(pat)}), fn.substitute(s, {lua_str(pat)}, {lua_str(sub)}, {lua_str(flags)}) }}\n"
        )
    if kind == 5:
        # Nested substitute inside \= expression
        return (
            f"local s = {lua_str(s)}\n"
            f"local r = fn.substitute(s, '\\\\v(\\\\w+)', '\\\\=toupper(substitute(submatch(1), \"a\", \"@\", \"g\")) . \":\" . strchars(submatch(1))', 'g')\n"
            f"return {{ r, fn.tolower(s), fn.toupper(s) }}\n"
        )
    if kind == 6:
        idx = rng.randint(0, 8)
        return (
            f"local s = {lua_str(s)}\n"
            f"return {{ fn.byteidx(s, {idx}), fn.byteidxcomp(s, {idx}), fn.charidx(s, {idx}), fn.charidx(s, {idx}, 1) }}\n"
        )
    keys = [f"k{rng.randint(0, 5)}" for _ in range(rng.randint(1, 6))]
    d = {k: rng.randint(-10, 10) for k in keys}
    return (
        f"local expr = 'sort(keys(' .. {lua_str(json.dumps(d))} .. '))'\n"
        f"return {{ fn.eval(expr), fn.eval('len(' .. {lua_str(json.dumps(d))} .. ')') }}\n"
    )


def gen_syntax_case(seed: int) -> str:
    rng = random.Random(seed ^ 0x3000_0003)
    kw1 = rng.choice(["if", "local", "return", "def", "fn"])
    kw2 = rng.choice(["else", "end", "while", "for", "let"])
    lines = []
    tokens = [
        kw1, kw2, "foo", "bar_1", "12345", '"str_한글_val"',
        "-- comment", "한글", "日本語", "🚀rock", "0x1f",
    ]
    for _ in range(rng.randint(3, 6)):
        lines.append(" ".join(rng.choice(tokens) for _ in range(rng.randint(2, 6))))
    use_ic = rng.choice(["case match", "case ignore"])
    probe_row = rng.randint(1, len(lines))
    probe_col = rng.randint(1, max(1, len(lines[probe_row - 1].encode("utf-8"))))
    rg = rng.choice(["true", "false"])
    erg = rng.choice(["true", "false"])
    return (
        f"vim.cmd('syntax clear')\n"
        f"vim.cmd('syntax {use_ic}')\n"
        f"vim.cmd('syntax keyword FzKw {kw1} {kw2}')\n"
        f"vim.cmd([[syntax match FzNum /\\<\\d\\+\\>/]])\n"
        f"vim.cmd([[syntax match FzTodo /TODO/ contained]])\n"
        f"vim.cmd([[syntax region FzStr start=+\"+ end=+\"+ contains=FzTodo]])\n"
        f"vim.cmd('hi link FzKw Keyword')\n"
        f"vim.cmd('hi link FzNum Number')\n"
        f"vim.cmd('hi link FzStr String')\n"
        f"api.nvim_buf_set_lines(0, 0, -1, false, {lua_list(lines)})\n"
        f"local ns = api.nvim_create_namespace('fz_ns_{seed}')\n"
        f"local l0 = api.nvim_buf_get_lines(0, 0, 1, false)[1]\n"
        f"local mark_id = api.nvim_buf_set_extmark(0, ns, 0, 0, {{ hl_group = 'WarningMsg', end_row = 0, end_col = math.min(3, #l0), right_gravity = {rg}, end_right_gravity = {erg} }})\n"
        f"local mid = fn.matchadd('Search', {lua_str(kw1)})\n"
        f"local mp = fn.matchaddpos('ErrorMsg', {{ {{ 1, 1, 3 }} }})\n"
        f"local sid = fn.synID({probe_row}, {probe_col}, 1)\n"
        f"local name = fn.synIDattr(sid, 'name')\n"
        f"local trans = fn.synIDattr(fn.synIDtrans(sid), 'name')\n"
        f"vim.o.undolevels = vim.o.undolevels\n"
        f"api.nvim_buf_set_lines(0, 0, 1, false, {{ 'PREFIX_' .. l0 }})\n"
        f"local ext_after_edit = api.nvim_buf_get_extmark_by_id(0, ns, mark_id, {{ details = true }})\n"
        f"vim.cmd('silent undo')\n"
        f"local ext_after_undo = api.nvim_buf_get_extmark_by_id(0, ns, mark_id, {{ details = true }})\n"
        f"vim.cmd('silent redo')\n"
        f"local ext_after_redo = api.nvim_buf_get_extmark_by_id(0, ns, mark_id, {{ details = true }})\n"
        f"fn.matchdelete(mid)\n"
        f"fn.matchdelete(mp)\n"
        f"api.nvim_buf_clear_namespace(0, ns, 0, -1)\n"
        f"return {{ name = name, trans = trans, edit = {{ ext_after_edit[1], ext_after_edit[2], ext_after_edit[3] and ext_after_edit[3].end_col }}, undo = {{ ext_after_undo[1], ext_after_undo[2], ext_after_undo[3] and ext_after_undo[3].end_col }}, redo = {{ ext_after_redo[1], ext_after_redo[2], ext_after_redo[3] and ext_after_redo[3].end_col }} }}\n"
    )


def gen_regex_case(seed: int) -> str:
    rng = random.Random(seed ^ 0x4000_0004)
    lines = []
    atoms = [
        "foo", "FOO", "bar", "baz", "123", "456", "abc_def",
        "한글", "가나다", "日本語", "中文", "🚀rocket", "🔥fire",
        "kelvin", "\u212aelvin", "straße", "e\u0301clair", "a1b2", "   ",
    ]
    for _ in range(rng.randint(4, 10)):
        lines.append(" ".join(rng.choice(atoms) for _ in range(rng.randint(2, 5))))
    patterns = [
        r"\v(foo|bar)_\w*",
        r"\v(foo|bar)\s+\d+",
        r"\v(abc)@<=_def",
        r"\vfoo(bar)@!",
        r"\v(\w+)\s+\1",
        r"\v\zs\d+\ze",
        r"\c\vkelvin|foo",
        r"\C\vFOO|bar",
        r"\Mfoo",
        r"\Vfoo",
        r"[가-힣]\+",
        r"\<[a-zA-Z]\+\>",
        r"^.\{2,8}$",
        r"\v(한글|日本語|中文)\s*\w*",
        r"\v(🚀|🔥)[a-z]+",
        r"\v[a-z]{2,4}\d*",
        r"\v\c(s|k)[a-z]+",
        r"foo.*bar",
        r"a\+b\?",
    ]
    pat = rng.choice(patterns)
    ic = rng.choice(["true", "false"])
    scs = rng.choice(["true", "false"])
    magic = rng.choice(["true", "false"])
    mode = seed % 4
    if mode == 0:
        # :s/pat/[&]/ge
        sub_code = (
            f"local ok_s = pcall(vim.cmd, 'silent %s/' .. fn.escape({lua_str(pat)}, '/') .. '/[&]/ge')\n"
            f"local after_sub = api.nvim_buf_get_lines(0, 0, -1, false)\n"
        )
    elif mode == 1:
        # :s/pat/\=nested_regex_expr/ge (tests reentrant vim_regexec + submatch + TLS scratch)
        sub_code = (
            f"local ok_s = pcall(vim.cmd, 'silent %s/' .. fn.escape({lua_str(pat)}, '/') .. [[/\\=substitute(submatch(0), '\\v[aeiou0-9]', '#', 'g') . ':' . strchars(submatch(0))/ge]])\n"
            f"local after_sub = api.nvim_buf_get_lines(0, 0, -1, false)\n"
        )
    elif mode == 2:
        # :g/pat/d
        sub_code = (
            f"local ok_s = pcall(vim.cmd, 'silent g/' .. fn.escape({lua_str(pat)}, '/') .. '/d')\n"
            f"local after_sub = api.nvim_buf_get_lines(0, 0, -1, false)\n"
        )
    else:
        sub_code = "local ok_s = true\nlocal after_sub = nil\n"
    return (
        f"vim.o.ignorecase = {ic}\n"
        f"vim.o.smartcase = {scs}\n"
        f"vim.o.magic = {magic}\n"
        f"api.nvim_buf_set_lines(0, 0, -1, false, {lua_list(lines)})\n"
        f"vim.cmd('1')\n"
        f"local hits = {{}}\n"
        f"for _ = 1, 6 do\n"
        f"  local ok_f, l = pcall(fn.search, {lua_str(pat)}, 'W')\n"
        f"  if not ok_f or l == 0 then break end\n"
        f"  local pos = api.nvim_win_get_cursor(0)\n"
        f"  hits[#hits + 1] = {{ pos[1], pos[2] }}\n"
        f"end\n"
        f"local ok_ml, ml = pcall(fn.matchlist, table.concat({lua_list(lines)}, '\\n'), {lua_str(pat)})\n"
        f"{sub_code}"
        f"vim.o.magic = true\n"
        f"return {{ hits = hits, ok_ml = ok_ml, ml = ok_ml and ml or nil, ok_s = ok_s, after_sub = after_sub }}\n"
    )


def gen_memline_case(seed: int) -> str:
    rng = random.Random(seed ^ 0x5000_0005)
    init_n = rng.randint(5, 25)
    glyphs = ["x", "한", "日", "中", "🚀", "🔥", "e\u0301"]
    init_lines = [
        f"L{i:02d}_" + (rng.choice(glyphs) * rng.randint(1, 12))
        for i in range(1, init_n + 1)
    ]
    ops = []
    n_ops = rng.randint(6, 15)
    for step in range(n_ops):
        op = rng.choice([
            "replace_same", "replace_grow", "replace_shrink",
            "insert", "delete_range", "delete_all", "sub_lines", "undo", "redo",
        ])
        if op == "replace_same":
            ops.append(
                f"do\n"
                f"  local cnt = api.nvim_buf_line_count(0)\n"
                f"  local s = math.min({rng.randint(0, 20)}, cnt - 1)\n"
                f"  local e = math.min(s + {rng.randint(1, 5)}, cnt)\n"
                f"  local rep = {{}}\n"
                f"  for k = 1, (e - s) do rep[k] = 'S{step}_' .. k .. '_한글🚀' end\n"
                f"  vim.o.undolevels = vim.o.undolevels\n"
                f"  api.nvim_buf_set_lines(0, s, e, false, rep)\n"
                f"end\n"
            )
        elif op == "replace_grow":
            payload = (rng.choice(["G", "한", "🚀"]) * rng.randint(20, 60))
            ops.append(
                f"do\n"
                f"  local cnt = api.nvim_buf_line_count(0)\n"
                f"  local s = math.min({rng.randint(0, 20)}, cnt - 1)\n"
                f"  local _ = fn.line2byte(s + 1)\n"
                f"  vim.o.undolevels = vim.o.undolevels\n"
                f"  api.nvim_buf_set_lines(0, s, s + 1, false, {{ {lua_str(payload)} }})\n"
                f"end\n"
            )
        elif op == "replace_shrink":
            ops.append(
                f"do\n"
                f"  local cnt = api.nvim_buf_line_count(0)\n"
                f"  local s = math.min({rng.randint(0, 20)}, cnt - 1)\n"
                f"  local _ = fn.line2byte(s + 1)\n"
                f"  vim.o.undolevels = vim.o.undolevels\n"
                f"  api.nvim_buf_set_lines(0, s, s + 1, false, {{ 'z' }})\n"
                f"end\n"
            )
        elif op == "insert":
            k = rng.randint(1, 6)
            ins = [f"I{step}_{j}_한글" for j in range(k)]
            ops.append(
                f"do\n"
                f"  local cnt = api.nvim_buf_line_count(0)\n"
                f"  local s = math.min({rng.randint(0, 25)}, cnt)\n"
                f"  vim.o.undolevels = vim.o.undolevels\n"
                f"  api.nvim_buf_set_lines(0, s, s, false, {lua_list(ins)})\n"
                f"end\n"
            )
        elif op == "delete_range":
            ops.append(
                f"do\n"
                f"  local cnt = api.nvim_buf_line_count(0)\n"
                f"  if cnt > 1 then\n"
                f"    local s = math.min({rng.randint(0, 20)}, cnt - 1)\n"
                f"    local e = math.min(s + {rng.randint(1, 8)}, cnt)\n"
                f"    vim.o.undolevels = vim.o.undolevels\n"
                f"    api.nvim_buf_set_lines(0, s, e, false, {{}})\n"
                f"  end\n"
                f"end\n"
            )
        elif op == "delete_all":
            ops.append(
                "vim.o.undolevels = vim.o.undolevels\n"
                "vim.cmd('silent %d')\n"
            )
        elif op == "sub_lines":
            ops.append(
                "vim.o.undolevels = vim.o.undolevels\n"
                "pcall(vim.cmd, [[silent %s/\\vL\\d\\d/M99/ge]])\n"
            )
        elif op == "undo":
            ops.append("pcall(vim.cmd, 'silent undo')\n")
        else:
            ops.append("pcall(vim.cmd, 'silent redo')\n")
    return (
        f"api.nvim_buf_set_lines(0, 0, -1, false, {lua_list(init_lines)})\n"
        f"local b = api.nvim_get_current_buf()\n"
        f"local ns = api.nvim_create_namespace('fz_ml_{seed}')\n"
        f"api.nvim_buf_set_extmark(b, ns, 0, 0, {{ right_gravity = true }})\n"
        f"api.nvim_buf_set_extmark(b, ns, math.min(2, {init_n - 1}), 0, {{ right_gravity = false, end_row = math.min(3, {init_n - 1}), end_col = 1, end_right_gravity = true }})\n"
        f"local events = {{}}\n"
        f"api.nvim_buf_attach(b, false, {{\n"
        f"  on_bytes = function(_, _, _, sr, sc, sb, oer, oec, oeb, ner, nec, neb)\n"
        f"    events[#events + 1] = {{ sr, sc, sb, oer, oec, oeb, ner, nec, neb }}\n"
        f"  end,\n"
        f"}})\n"
        + "".join(ops)
        + "local cnt = api.nvim_buf_line_count(0)\n"
        "local l2b = {}\n"
        "for i = 1, cnt + 1 do l2b[i] = fn.line2byte(i) end\n"
        "local raw_marks = api.nvim_buf_get_extmarks(b, ns, 0, -1, { details = true })\n"
        "local marks = {}\n"
        "for i, m in ipairs(raw_marks) do\n"
        "  marks[i] = { m[2], m[3], m[4] and m[4].end_row or -1, m[4] and m[4].end_col or -1 }\n"
        "end\n"
        "api.nvim_buf_clear_namespace(b, ns, 0, -1)\n"
        "return { cnt = cnt, lines = api.nvim_buf_get_lines(0, 0, -1, false), l2b = l2b, marks = marks, events = events }\n"
    )


GENERATORS = {
    "complete": gen_complete_case,
    "eval": gen_eval_case,
    "syntax": gen_syntax_case,
    "regex": gen_regex_case,
    "memline": gen_memline_case,
}


def build_batch_lua(domain: str, seeds: list[int], out_path: Path) -> str:
    gen = GENERATORS[domain]
    parts = [
        "local api = vim.api\n",
        "local fn = vim.fn\n",
        "_G._fz_comp_last = {}\n",
        "function _G._fz_comp_cap()\n",
        "  local w = {}\n",
        "  for _, m in ipairs(fn.complete_info({ 'matches' }).matches or {}) do w[#w + 1] = m.word end\n",
        "  _G._fz_comp_last = w\n",
        "  return ''\n",
        "end\n",
        "vim.cmd([[inoremap <expr> <F2> v:lua._fz_comp_cap()]])\n",
        "local results = {}\n",
    ]
    for s in seeds:
        body = gen(s)
        parts.append(
            f"do\n"
            f"  vim.cmd('enew!')\n"
            f"  local ok, val = pcall(function()\n"
            f"{body}"
            f"  end)\n"
            f"  results[{lua_str(str(s))}] = {{ ok = ok, val = ok and val or tostring(val) }}\n"
            f"end\n"
        )
    parts.append(
        f"local f = assert(io.open({lua_str(str(out_path))}, 'w'))\n"
        f"f:write(vim.json.encode(results))\n"
        f"f:close()\n"
    )
    return "".join(parts)


def run_batch(binary: Path, runtime: Path | None, domain: str, seeds: list[int]) -> dict:
    with tempfile.TemporaryDirectory(prefix=f"fz-{domain}-") as td:
        tdp = Path(td)
        script = tdp / "batch.lua"
        out_json = tdp / "out.json"
        script.write_text(build_batch_lua(domain, seeds, out_json))
        env = editor_env(binary)
        env.pop("NVIM", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        p = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-c", f"luafile {script}", "-c", "qa!"],
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            timeout=120,
        )
        if p.returncode != 0 or not out_json.exists():
            raise RuntimeError(
                f"{binary} failed on {domain} seeds {seeds[0]}..{seeds[-1]} rc={p.returncode}: {p.stderr[-500:]}"
            )
        return json.loads(out_json.read_text())


def main() -> int:
    ap = argparse.ArgumentParser(description="v0.5.0 5-domain differential fuzzer (rvim vs nvim 0.12.6)")
    ap.add_argument("rvi", nargs="?", default=str(ROOT / "target/release/rvi"))
    ap.add_argument("--oracle", default=str(DEFAULT_ORACLE))
    ap.add_argument("--domains", default="all", help="Comma-separated domains or 'all'")
    ap.add_argument("--seeds-per-domain", type=int, default=300)
    ap.add_argument("--seed-start", type=int, default=0)
    ap.add_argument("--batch-size", type=int, default=150)
    ap.add_argument("--max-failures", type=int, default=10)
    args = ap.parse_args()

    rvi = Path(args.rvi).resolve()
    oracle = Path(args.oracle).resolve()
    runtime = ROOT / "runtime"
    assert rvi.is_file(), f"missing rvi binary at {rvi}"
    assert oracle.is_file(), f"missing oracle nvim at {oracle}"

    domains = list(ALL_DOMAINS) if args.domains == "all" else [d.strip() for d in args.domains.split(",") if d.strip()]
    for d in domains:
        if d not in GENERATORS:
            ap.error(f"unknown domain {d!r}; choose from {ALL_DOMAINS}")

    t0 = time.monotonic()
    total_seeds = 0
    failures = []

    for domain in domains:
        d_start = time.monotonic()
        d_fail = 0
        d_ok = 0
        all_seeds = list(range(args.seed_start, args.seed_start + args.seeds_per_domain))
        for off in range(0, len(all_seeds), args.batch_size):
            batch = all_seeds[off : off + args.batch_size]
            want = run_batch(oracle, None, domain, batch)
            got = run_batch(rvi, runtime, domain, batch)
            for s in batch:
                total_seeds += 1
                k = str(s)
                if got.get(k, {}).get("ok") is True:
                    d_ok += 1
                if got.get(k) != want.get(k):
                    d_fail += 1
                    failures.append((domain, s, got.get(k), want.get(k)))
                    if len(failures) <= args.max_failures:
                        print(f"MISMATCH domain={domain} seed={s}:")
                        print(f"  repro: python3 tests/diff_fuzz_v050.py {rvi} --domains {domain} --seed-start {s} --seeds-per-domain 1")
                        print(f"  got ={json.dumps(got.get(k), ensure_ascii=False)[:300]}")
                        print(f"  want={json.dumps(want.get(k), ensure_ascii=False)[:300]}")
                    if len(failures) >= args.max_failures:
                        break
            if len(failures) >= args.max_failures:
                break
        dt = time.monotonic() - d_start
        print(f"[diff_fuzz] domain={domain:8s} seeds={len(all_seeds):4d} ok={d_ok:4d} mismatches={d_fail} ({dt:.2f}s)")
        if len(failures) >= args.max_failures:
            break

    elapsed = time.monotonic() - t0
    if failures:
        print(f"FAIL diff_fuzz_v050 ({len(failures)} mismatches across {total_seeds} seeds in {elapsed:.2f}s)")
        return 1
    print(f"PASS diff_fuzz_v050 ({total_seeds} seeds across {len(domains)} domains, 0 mismatches in {elapsed:.2f}s)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
