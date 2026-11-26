//! Default option overrides from `runtime/lua/vim/_core/defaults.lua` (L1109-1117).

use super::DefaultsHost;

/// Default `'grepprg'` value when `rg` is executable (`defaults.lua` L1114).
pub(crate) const RG_GREPPRG: &str = "rg --vimgrep -uu ";

/// Default `'grepformat'` value when `rg` is executable (`defaults.lua` L1115).
pub(crate) const RG_GREPFORMAT: &str = "%f:%l:%c:%m";

/// Number of options set when `rg` is available.
pub(crate) const DEFAULT_OPTION_COUNT: usize = 2;

/// Applies default options that depend on host environment probes.
pub(crate) fn apply_default_options<H: DefaultsHost>(host: &mut H) {
    if host.is_executable("rg") {
        host.set_string_option("grepprg", RG_GREPPRG);
        host.set_string_option("grepformat", RG_GREPFORMAT);
    }
}
