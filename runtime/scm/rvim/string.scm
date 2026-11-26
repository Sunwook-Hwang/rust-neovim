;; Exact Lua 5.1 / LuaJIT 2.1 string pattern matcher, byte-string primitives,
;; and `string.format` backed by Rust built-in module `rvim/string`.

(require-builtin rvim/string)

(provide string/find
         string/match
         string/gmatch
         string/gsub
         string/format
         string/byte-len
         string/sub
         string/byte
         string/char
         string/rep
         lua-find
         lua-match
         lua-gmatch
         lua-gsub
         lua-format
         lua-byte-len
         lua-sub
         lua-byte
         lua-char
         lua-rep)
