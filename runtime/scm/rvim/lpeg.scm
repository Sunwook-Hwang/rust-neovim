;; rvim/lpeg — Public facade for pure-Rust LPeg 1.1.0 PEG engine (`rvim/lpeg` builtin).
;; Zero Lua bridge calls.

(require-builtin rvim/lpeg)

(provide
  lpeg/P
  lpeg/B
  lpeg/R
  lpeg/S
  lpeg/V
  lpeg/locale
  lpeg/C
  lpeg/Carg
  lpeg/Cb
  lpeg/Cc
  lpeg/Cf
  lpeg/Cg
  lpeg/Cmt
  lpeg/Cp
  lpeg/Cs
  lpeg/Ct
  lpeg/match
  lpeg/setmaxstack
  lpeg/type
  lpeg/version
  lpeg/seq
  lpeg/choice
  lpeg/diff
  lpeg/not
  lpeg/and
  lpeg/rep
  lpeg/div)
