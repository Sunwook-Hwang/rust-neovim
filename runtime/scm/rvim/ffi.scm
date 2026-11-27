;; rvim/ffi — Safe Steel equivalents for the 20 LuaJIT `ffi.C` plugin symbols.

(require-builtin rvim/ffi)

(provide
  ffi/cancel-redo
  ffi/columns
  ffi/rows
  ffi/state
  ffi/block-autocmds
  ffi/unblock-autocmds
  ffi/build-stl-str-hl
  ffi/channel-close
  ffi/curbuf
  ffi/curwin
  ffi/display-tick
  ffi/find-buffer-by-handle
  ffi/find-window-by-handle
  ffi/fold-info
  ffi/ml-get-buf
  ffi/next-namespace-id
  ffi/utf-ptr2len
  ffi/win-col-off
  ffi/xmalloc
  ffi/xfree)
