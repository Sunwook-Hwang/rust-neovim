//! What the key loop runs.

/// A mode of the editor with its own state (nvim's `VimState`).
pub trait InputMode {
    /// Called before a key is waited for. 0 ends the mode, -1 calls it again, 1 goes on.
    fn check(&mut self) -> i32;

    /// Takes `key`. 0 ends the mode, -1 waits for the next key without a check, 1 goes on.
    fn execute(&mut self, key: i32) -> i32;

    /// Draws what [`Self::check`] put off until the end of the frame, because a key has come before that. A mode
    /// that puts nothing off needs none.
    fn draw(&mut self) {}
}
