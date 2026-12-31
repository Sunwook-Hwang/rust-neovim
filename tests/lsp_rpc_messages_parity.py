#!/usr/bin/env python3
"""A language server that sends pieces, broken messages or large ones is handled as in nvim, and a function that the user wraps is called."""

import sys

from _lua_cases import compare

if __name__ == "__main__":
    sys.exit(compare(sys.argv, ["lsp_rpc"]))
