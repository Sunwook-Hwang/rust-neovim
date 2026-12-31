#!/usr/bin/env python3
"""A highlight group may link to a number that is no group: nothing follows such a link (#758).

nvim 0.12.6 takes any number from Lua in `nvim_set_hl()` (from Vim script it is 0 then) and reads memory behind its table when it shows the group, or draws
with a namespace that has such a link. rvim gives the group without the link, and with it once the group exists. What
nvim does with a number that is a group is compared. usage: highlight_link_to_no_group_parity.py [binary]
"""

import sys

from _same_answers import DEFAULT, _answers, compare

NO_GROUP = r"""
func Add(what)
  call add(g:o, string(a:what))
endfunc
lua SetLink = function(ns, name, link) vim.api.nvim_set_hl(ns, name, { link = link }) end
call nvim_buf_set_lines(0, 0, -1, 0, ['text'])
let ns = nvim_create_namespace('n')
call nvim_buf_set_extmark(0, ns, 0, 0, {'end_col': 4, 'hl_group': 'HD'})
for link in [99999, 2147483647]
  call v:lua.SetLink(0, 'HD', link)
  call Add(nvim_get_hl(0, {'name': 'HD'}))
  call Add(has_key(nvim_get_hl(0, {}).HD, 'link'))
  call Add(execute('hi HD'))
  call Add(synIDtrans(hlID('HD')) == hlID('HD'))
  call nvim_set_hl(0, 'HD', {'update': v:true, 'bold': v:true})
  call Add(nvim_get_hl(0, {'name': 'HD'}))
  call v:lua.SetLink(ns, 'HD', link)
  call nvim_set_hl_ns(ns)
  redraw!
  call Add(nvim_get_hl(ns, {'name': 'HD'}))
  call nvim_set_hl_ns(0)
  syntax clear
  syn keyword HD text
  call Add(execute('syn list HD') =~ 'HD')
  redraw!
endfor
hi Next gui=bold
call v:lua.SetLink(0, 'Next', hlID('Next') + 1)
call Add(nvim_get_hl(0, {'name': 'Next'}))
hi LinkedLater gui=italic
call Add(nvim_get_hl(0, {'name': 'Next'}))
"""
WANTED = [
    "run 0: exit 0, said ''",
    *[
        "{}",
        "0",
        r"'\nHD             xxx cleared'",
        "1",
        "{'bold': v:true, 'cterm': {'bold': v:true}}",
        "{}",
        "1",
    ]
    * 2,
    "{}",
    "{'link': 'LinkedLater'}",
]
GROUP = r"""
lua SetLink = function(ns, name, link) vim.api.nvim_set_hl(ns, name, { link = link }) end
for [link, set] in [-1, 0, 1, hlID('Comment')]->map({_, v -> [[v, 'call v:lua.SetLink(ns, "HD", link)'], [v, 'call nvim_set_hl(ns, "HD", {"link": link})']]})->flattennew(1)
  for ns in [0, nvim_create_namespace('n')]
    exe set
    call add(g:o, string([link, ns, nvim_get_hl(ns, {'name': 'HD'}), execute('hi HD'), synIDtrans(hlID('HD')) == hlID('HD')]))
  endfor
  call nvim_set_hl(0, 'HD', {'update': v:true, 'bold': v:true})
  call add(g:o, string(nvim_get_hl(0, {'name': 'HD'})))
endfor
"""


def main() -> int:
    binary = sys.argv[1] if len(sys.argv) > 1 else DEFAULT
    actual = [line.replace("\0", r"\n") for line in _answers(binary, NO_GROUP, 1)]
    wrong = [pair for pair in zip(WANTED, actual) if pair[0] != pair[1]]
    for wanted, got in wrong:
        print(f"  wanted: {wanted}\n  rvim:   {got[:300]}")
    if wrong or len(actual) != len(WANTED):
        print(f"FAIL: {len(wrong)} of {len(WANTED)} answers differ, {len(actual)} answers")
        return 1
    return compare(sys.argv, GROUP)


if __name__ == "__main__":
    sys.exit(main())
