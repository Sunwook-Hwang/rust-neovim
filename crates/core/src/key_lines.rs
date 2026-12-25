//! The line sources that read what the user types.
use crate::{upcalls_features, upcalls_l5_input};
use reovim_base::line_source::{LineSource, SourceKind, SourceLine};

/// The `:` prompt: of Ex mode, of a `:` in Normal mode, and for the lines of a register that runs.
pub struct ExPrompt;

impl LineSource for ExPrompt {
    fn next_line(&self, prompt: i32, indent: i32, _join: bool) -> Option<SourceLine> {
        upcalls_features::reovim_upcall_feat_cmp_ex_prompt_line(prompt, indent)
    }
    fn kind(&self) -> SourceKind {
        SourceKind::ExPrompt
    }
}

/// The keys between `<Cmd>` and the `<CR>` that ends it.
pub struct CommandKeys;

impl LineSource for CommandKeys {
    fn next_line(&self, _prompt: i32, _indent: i32, _join: bool) -> Option<SourceLine> {
        upcalls_l5_input::reovim_upcall_l5i_buf_command_key_line()
    }
}
