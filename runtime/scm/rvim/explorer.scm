;; rvim/explorer — Native Rust directory explorer scanning, sorting, IDs, and tree parsing facade.

(require-builtin rvim/explorer)

(provide
  explorer/render!
  explorer/parse-rows
  explorer/draw-marks
  explorer/entry
  explorer/originals
  explorer/invalidate!
  explorer/mark-copied!
  explorer/rename-ids!
  explorer/wipeout!
  explorer-render
  explorer-parse-rows
  explorer-draw-marks
  explorer-entry
  explorer-originals
  explorer-invalidate
  explorer-mark-copied
  explorer-rename-ids
  explorer-wipeout)

(define explorer/render! explorer-render)
(define explorer/parse-rows explorer-parse-rows)
(define explorer/draw-marks explorer-draw-marks)
(define explorer/entry explorer-entry)
(define explorer/originals explorer-originals)
(define explorer/invalidate! explorer-invalidate)
(define explorer/mark-copied! explorer-mark-copied)
(define explorer/rename-ids! explorer-rename-ids)
(define explorer/wipeout! explorer-wipeout)
