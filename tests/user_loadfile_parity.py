#!/usr/bin/env python3
"""A `loadfile` of the user gets every Lua file, as in nvim."""

import sys

from _lua_cases import compare

if __name__ == "__main__":
    sys.exit(compare(sys.argv, ["loadfile"]))
