#!/usr/bin/env python3
"""The items that a completion result of a server becomes are those of nvim, whatever the result holds."""

import sys

from _lua_cases import compare

if __name__ == "__main__":
    sys.exit(compare(sys.argv, ["completion_items"]))
