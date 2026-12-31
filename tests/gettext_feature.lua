-- nvim 0.12.6 answers has('gettext') with 1 in every release, also in those without libintl.
assert(vim.fn.has('gettext') == 1, "has('gettext') is not 1")
