;; Bulk theme JSON application facade (`rvim/theme`).
;; Backed directly by Rust `crate::highlight::theme_json` (`BuiltInModule "rvim/theme"`).

(require-builtin rvim/theme)

(provide apply-theme-json
         apply-theme-json-file)
