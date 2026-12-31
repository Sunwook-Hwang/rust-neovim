#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.lpeg (P, B, R, S, V, locale, C, Carg, Cb, Cc, Cf, Cg, Cmt, Cp, Cs, Ct, match,
setmaxstack, type, version) and vim.re (compile, find, gsub, match, updatelocale),
rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local lpeg = vim.lpeg
local re = vim.re

local lua = {}

-- 1. version, type, setmaxstack
lua.version = type(lpeg.version) == "function" and lpeg.version() or lpeg.version
lua.type_pat = lpeg.type(lpeg.P("abc"))
lua.type_nonpat = lpeg.type("abc") == nil
lpeg.setmaxstack(500)

-- 2. P, R, S, match, init (positive & negative), failure
local word = lpeg.R("az") ^ 1 * -1
lua.match_ok = lpeg.match(word, "hello")
lua.match_fail = lpeg.match(word, "1hello") == nil
lua.match_init = lpeg.match(lpeg.C(lpeg.R("09") ^ 1), "abc123", 4)
lua.match_neg_init = lpeg.match(lpeg.C(lpeg.S("xyz") ^ 1), "abxyz", -3)

-- 3. B (behind)
local behind_pat = lpeg.P("ab") * lpeg.B("ab") * lpeg.C(lpeg.S("xyz"))
lua.behind = lpeg.match(behind_pat, "aby")

-- 4. V (recursive grammar: balanced parens)
local bal = lpeg.P({ "(" * ((1 - lpeg.S("()")) + lpeg.V(1)) ^ 0 * ")" })
lua.grammar_ok = lpeg.match(bal, "((abc))")
lua.grammar_fail = lpeg.match(bal, "((abc)") == nil

-- 5. locale
local loc = lpeg.locale()
lua.locale_digit = lpeg.match(lpeg.C(loc.digit ^ 1), "42abc")
lua.locale_alpha = lpeg.match(lpeg.C(loc.alpha ^ 1), "hi99")

-- 6. C, Cp, Cc, Carg
lua.cap_pos = { lpeg.match(lpeg.Cp() * lpeg.P("hi") * lpeg.Cp(), "hi!") }
lua.cap_const = { lpeg.match(lpeg.Cc("a", 7), "x") }
lua.cap_arg = lpeg.match(lpeg.Carg(2), "x", 1, "first", "second")

-- 7. Cg + Cb (named group + back capture)
local gpat = lpeg.Cg(lpeg.C(lpeg.R("az") ^ 1), "tag") * "=" * lpeg.Cb("tag")
lua.cap_back = lpeg.match(gpat, "foo=bar")

-- 8. Ct (table capture: list & named)
local ct_list = lpeg.Ct(lpeg.C(lpeg.R("az") ^ 1) * "," * lpeg.C(lpeg.R("09") ^ 1))
lua.ct_list = lpeg.match(ct_list, "abc,123")
local ct_named = lpeg.Ct(lpeg.Cg(lpeg.C(lpeg.R("az") ^ 1), "k") * "=" * lpeg.Cg(lpeg.C(lpeg.R("09") ^ 1), "v"))
lua.ct_named = lpeg.match(ct_named, "age=42")

-- 9. Cs (substitution capture)
local cs_pat = lpeg.Cs((lpeg.P("xxx") / "World" + 1) ^ 0)
lua.cs = lpeg.match(cs_pat, "Hello, xxx!")

-- 10. Cf (fold capture)
local num = lpeg.R("09") ^ 1 / tonumber
local sum_pat = lpeg.Cf(num * ("," * num) ^ 0, function(a, b) return a + b end)
lua.cf = lpeg.match(sum_pat, "10,30,43")

-- 11. Cmt (match-time capture)
local cmt_pat = lpeg.Cmt(lpeg.C(lpeg.R("09") ^ 1), function(_s, i, cap)
  if tonumber(cap) > 10 then
    return i, tonumber(cap) * 2
  end
  return false
end)
lua.cmt_ok = lpeg.match(cmt_pat, "25")
lua.cmt_fail = lpeg.match(cmt_pat, "5") == nil

-- 12. vim.re: updatelocale, compile, match, find, gsub
re.updatelocale()
local re_p = re.compile("{%a+} '=' {%d+}")
lua.re_match = { re.match("foo=123", re_p) }
lua.re_find = { re.find("hello world!", "'world'") }
lua.re_gsub = re.gsub("a1b22c333", "%d+", "#")
local re_gram = re.compile([[
  expr <- '(' ([^()] / expr)* ')'
]])
lua.re_grammar = re.match("((x))", re_gram)

vim.fn.writefile({ vim.json.encode(lua) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    return [] if got.get("match_ok") == 6 and got.get("cf") == 83 else [f"rvim lpeg results look wrong: {got}"]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
