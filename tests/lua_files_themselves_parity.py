#!/usr/bin/env python3
"""A function of the Lua runtime is defined at the line of nvim, and its errors name that line."""

import sys

from _lua_cases import compare

if __name__ == "__main__":
    sys.exit(compare(sys.argv, ["files_themselves"]))
