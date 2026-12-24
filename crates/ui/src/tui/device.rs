//! Query terminal dimensions and adapt the libtermkey driver to the terminal device.
use super::{Tui, env};
use crate::ui_client::reovim_ui_client_set_size;

const DEFAULT_SIZE: (i32, i32) = (80, 24);

fn dimension(name: &str) -> Option<i32> {
    crate::api::command::parse_c_decimal_opt(&env(name)?)
}

impl Tui {
    pub(super) fn guess_size(&mut self) {
        let tty_size = if self.tty.is_tty() {
            self.tty.size()
        } else {
            None
        };
        let (width, height) = tty_size
            .or_else(|| {
                let rows = dimension("LINES")?;
                Some((dimension("COLUMNS")?, rows))
            })
            .unwrap_or_else(|| {
                let (lines, columns) = self.ti.size();
                (columns, lines)
            });
        let (width, height) = if width <= 0 || height <= 0 {
            DEFAULT_SIZE
        } else {
            (width, height)
        };
        self.set_size(width, height);
    }

    pub(crate) fn set_size(&mut self, width: i32, height: i32) {
        self.pending_resize_events = self.pending_resize_events.wrapping_add(1);
        self.width = width;
        self.height = height;
        reovim_ui_client_set_size(width, height);
    }

    pub(super) fn sigwinch(&mut self) {
        if !self.stopped && !self.resize_events_enabled {
            self.guess_size();
        }
    }
}
