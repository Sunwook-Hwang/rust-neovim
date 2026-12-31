#!/usr/bin/env python3
"""Broken text in the text functions of vim.uv gives the answer or the error of nvim, and so does an odd size."""

import sys

from _lua_cases import compare

if __name__ == "__main__":
    sys.exit(compare(sys.argv, ["uv_text"]))
