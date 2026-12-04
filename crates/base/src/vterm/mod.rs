//! Rust port of libvterm, the terminal emulator behind `:terminal`.
//!
//! Ported in phases (see `docs/optimization/port-libvterm.md`). Phase A holds
//! the escape-sequence parser and the character-set decoders. Phase B adds the
//! terminal state layer (cursor, modes, scrolling, tab stops, line info,
//! replies) and the pen (SGR attributes and colours). Phase C adds the screen
//! layer and the keyboard and mouse encoders, and drives `:terminal` from this
//! port (see `terminal/emulator.rs`); the C library is no longer called.
//!
//! Based on libvterm by Paul Evans, MIT license:
//!
//! > Copyright (c) 2008 Paul Evans <leonerd@leonerd.org.uk>
//! >
//! > Permission is hereby granted, free of charge, to any person obtaining a copy
//! > of this software and associated documentation files (the "Software"), to deal
//! > in the Software without restriction, including without limitation the rights
//! > to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! > copies of the Software, and to permit persons to whom the Software is
//! > furnished to do so, subject to the following conditions:
//! >
//! > The above copyright notice and this permission notice shall be included in
//! > all copies or substantial portions of the Software.
//! >
//! > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! > IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! > FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! > AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! > LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! > OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
//! > THE SOFTWARE.

pub mod encoding;
pub mod keyboard;
pub mod mouse;
pub mod parser;
pub mod pen;
pub mod screen;
pub mod state;

#[cfg(test)]
mod golden;
#[cfg(test)]
mod input_golden;
#[cfg(test)]
mod screen_golden;
#[cfg(test)]
mod state_golden;
