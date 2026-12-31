#!/usr/bin/env python3
"""Code of the user in the middle of what vim.lsp does, and JSON of every kind, end as in nvim."""

import sys

from _lua_cases import compare

if __name__ == "__main__":
    sys.exit(compare(sys.argv, ["lsp_own_code"]))
