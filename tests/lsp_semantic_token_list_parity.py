#!/usr/bin/env python3
"""The semantic tokens that a plugin can see, and the calls that it can wrap, are those of nvim."""

import sys

from _lua_cases import compare

if __name__ == "__main__":
    sys.exit(compare(sys.argv, ["semantic_tokens"]))
