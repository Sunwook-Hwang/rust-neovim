// Ported from libvterm mouse.c.
//
// Copyright (c) 2008-2023 Paul "LeoNerd" Evans <leonerd@leonerd.org.uk>
// Copyright (c) Neovim contributors
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to
// deal in the Software without restriction, including without limitation the
// rights to use, copy, modify, merge, publish, distribute, sublicense, and/or
// sell copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
// FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS
// IN THE SOFTWARE.

//! Zero-allocation mouse input encoder (`X10`, `UTF-8`, `SGR`, `rxvt`).

use super::keyboard::OutBuf;
use super::state::{
    C1_CSI, MOUSE_WANT_DRAG, MOUSE_WANT_MOVE, MouseProtocol, State, StateCallbacks,
};

impl State {
    fn output_mouse<C: StateCallbacks>(
        &self,
        mut code: i32,
        pressed: bool,
        modifiers: u32,
        mut col: i32,
        mut row: i32,
        cb: &mut C,
    ) {
        let mods = (modifiers << 2) as i32;
        let mut out = OutBuf::new();

        match self.mouse_protocol {
            MouseProtocol::X10 => {
                if col + 0x21 > 0xff {
                    col = 0xff - 0x21;
                }
                if row + 0x21 > 0xff {
                    row = 0xff - 0x21;
                }
                if !pressed {
                    code = 3;
                }
                if (code & 0x80) != 0 {
                    return;
                }
                out.push_ctrl(self.ctrl8bit, C1_CSI);
                out.push(b'M');
                out.push(((code | mods) + 0x20) as u8);
                out.push((col + 0x21) as u8);
                out.push((row + 0x21) as u8);
                cb.output(out.as_slice());
            }
            MouseProtocol::Utf8 => {
                if !pressed {
                    code = 3;
                }
                out.push_ctrl(self.ctrl8bit, C1_CSI);
                out.push(b'M');
                out.push_utf8((code | mods) + 0x20);
                out.push_utf8(col + 0x21);
                out.push_utf8(row + 0x21);
                cb.output(out.as_slice());
            }
            MouseProtocol::Sgr => {
                out.push_ctrl(self.ctrl8bit, C1_CSI);
                out.push(b'<');
                out.push_i32(code | mods);
                out.push(b';');
                out.push_i32(col + 1);
                out.push(b';');
                out.push_i32(row + 1);
                out.push(if pressed { b'M' } else { b'm' });
                cb.output(out.as_slice());
            }
            MouseProtocol::Rxvt => {
                if !pressed {
                    code = 3;
                }
                out.push_ctrl(self.ctrl8bit, C1_CSI);
                out.push_i32(code | mods);
                out.push(b';');
                out.push_i32(col + 1);
                out.push(b';');
                out.push_i32(row + 1);
                out.push(b'M');
                cb.output(out.as_slice());
            }
        }
    }

    /// Port of `vterm_mouse_move`.
    pub fn mouse_move<C: StateCallbacks>(&mut self, row: i32, col: i32, mod_bits: u32, cb: &mut C) {
        if col == self.mouse_col && row == self.mouse_row {
            return;
        }
        self.mouse_col = col;
        self.mouse_row = row;

        if ((self.mouse_flags & MOUSE_WANT_DRAG) != 0 && self.mouse_buttons != 0)
            || (self.mouse_flags & MOUSE_WANT_MOVE) != 0
        {
            if self.mouse_buttons != 0 {
                let button = (self.mouse_buttons as u32).trailing_zeros() as i32 + 1;
                if button < 4 {
                    self.output_mouse(button - 1 + 0x20, true, mod_bits, col, row, cb);
                } else if (8..12).contains(&button) {
                    self.output_mouse(button - 8 + 0x80 + 0x20, true, mod_bits, col, row, cb);
                }
            } else {
                self.output_mouse(3 + 0x20, true, mod_bits, col, row, cb);
            }
        }
    }

    /// Port of `vterm_mouse_button`.
    pub fn mouse_button<C: StateCallbacks>(
        &mut self,
        button: i32,
        pressed: bool,
        mod_bits: u32,
        cb: &mut C,
    ) {
        let old_buttons = self.mouse_buttons;

        if (1..=3).contains(&button) || (8..=11).contains(&button) {
            let bit = 1i32 << (button - 1);
            if pressed {
                self.mouse_buttons |= bit;
            } else {
                self.mouse_buttons &= !bit;
            }
        }

        // Most of the time we don't get button releases from wheel 4/5/6/7.
        if self.mouse_buttons == old_buttons && !(4..=7).contains(&button) {
            return;
        }

        if self.mouse_flags == 0 {
            return;
        }

        if button < 4 {
            self.output_mouse(
                button - 1,
                pressed,
                mod_bits,
                self.mouse_col,
                self.mouse_row,
                cb,
            );
        } else if button < 8 {
            self.output_mouse(
                button - 4 + 0x40,
                pressed,
                mod_bits,
                self.mouse_col,
                self.mouse_row,
                cb,
            );
        } else if button < 12 {
            self.output_mouse(
                button - 8 + 0x80,
                pressed,
                mod_bits,
                self.mouse_col,
                self.mouse_row,
                cb,
            );
        }
    }
}
