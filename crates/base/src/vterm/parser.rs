//! Escape-sequence parser, ported from libvterm `parser.c`.
//!
//! The parser splits terminal output into text runs, C0/C1 controls, escape
//! sequences, CSI sequences and string sequences (OSC, DCS, APC, PM, SOS), and
//! reports them through [`ParserCallbacks`]. String sequences arrive as
//! fragments, because one sequence can span several [`Parser::feed`] calls.

/// `CSI_ARGS_MAX`: the number of CSI arguments that are kept.
pub const CSI_ARGS_MAX: usize = 32;
/// `CSI_LEADER_MAX`: the leader keeps one byte less; DCS commands keep this many.
pub const CSI_LEADER_MAX: usize = 16;
/// `INTERMED_MAX`: intermediate bytes keep one byte less than this.
pub const INTERMED_MAX: usize = 16;

/// Value of a CSI argument that was not given (`CSI_ARG_MISSING`).
pub const CSI_ARG_MISSING: i64 = (1 << 31) - 1;
/// Flag set on a CSI argument that is followed by a `:` sub-parameter.
pub const CSI_ARG_FLAG_MORE: i64 = 1 << 31;
/// Mask that strips [`CSI_ARG_FLAG_MORE`] (`CSI_ARG_MASK`, an unsigned int).
pub const CSI_ARG_MASK: i64 = 0x7fff_ffff;

/// How a string sequence ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminator {
    /// `BEL` (0x07).
    Bel,
    /// `ST` (`ESC \` or the 8-bit 0x9c), also used for fragments that are not final.
    St,
}

/// One piece of an OSC, DCS, APC, PM or SOS string.
#[derive(Clone, Copy, Debug)]
pub struct StringFragment<'a> {
    pub bytes: &'a [u8],
    /// The first fragment of this string.
    pub initial: bool,
    /// The last fragment of this string.
    pub final_: bool,
    pub terminator: Terminator,
}

/// Receivers for parsed output. Every method defaults to ignoring its input,
/// like a NULL entry in libvterm's `VTermParserCallbacks`.
pub trait ParserCallbacks {
    /// Printable bytes, up to the end of the current write. Returns how many
    /// bytes were consumed; 0 is treated as 1.
    fn text(&mut self, _bytes: &[u8]) -> usize {
        0
    }
    fn control(&mut self, _control: u8) {}
    /// Intermediate bytes followed by the final byte.
    fn escape(&mut self, _bytes: &[u8]) {}
    /// `leader` and `intermed` are empty when absent. Each argument is the raw
    /// value: use [`CSI_ARG_MASK`], [`CSI_ARG_FLAG_MORE`] and [`CSI_ARG_MISSING`].
    fn csi(&mut self, _leader: &[u8], _args: &[i64], _intermed: &[u8], _command: u8) {}
    /// `command` is -1 when the OSC has no numeric command.
    fn osc(&mut self, _command: i32, _frag: StringFragment<'_>) {}
    fn dcs(&mut self, _command: &[u8], _frag: StringFragment<'_>) {}
    fn apc(&mut self, _frag: StringFragment<'_>) {}
    fn pm(&mut self, _frag: StringFragment<'_>) {}
    fn sos(&mut self, _frag: StringFragment<'_>) {}
    fn resize(&mut self, _rows: i32, _cols: i32) {}
    /// True when [`Parser::feed`] has to stop at the end of the sequence it just reported, so that
    /// its caller can act on it.
    fn pause(&self) -> bool {
        false
    }
}

/// Parser states, in libvterm order: every state from `OscCommand` on is a
/// string state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    Normal,
    CsiLeader,
    CsiArgs,
    CsiIntermed,
    DcsCommand,
    OscCommand,
    Osc,
    DcsVterm,
    Apc,
    Pm,
    Sos,
}

impl State {
    fn is_string(self) -> bool {
        self >= State::OscCommand
    }
}

/// The parser state of one terminal (`VTerm.parser`).
pub struct Parser {
    state: State,
    in_esc: bool,
    intermed: [u8; INTERMED_MAX],
    intermedlen: usize,
    leader: [u8; CSI_LEADER_MAX],
    leaderlen: usize,
    args: [i64; CSI_ARGS_MAX],
    /// Index of the argument being parsed. It may run past [`CSI_ARGS_MAX`];
    /// arguments beyond the array are ignored.
    argi: usize,
    osc_command: i32,
    dcs_command: [u8; CSI_LEADER_MAX],
    dcs_commandlen: usize,
    string_initial: bool,
    /// Report NUL and DEL (and CAN/SUB) through `control`. Set by the state layer.
    pub emit_nul: bool,
    /// UTF-8 mode: 8-bit C1 controls are not recognised.
    pub utf8: bool,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    pub fn new() -> Self {
        Self {
            state: State::Normal,
            in_esc: false,
            intermed: [0; INTERMED_MAX],
            intermedlen: 0,
            leader: [0; CSI_LEADER_MAX],
            leaderlen: 0,
            args: [0; CSI_ARGS_MAX],
            argi: 0,
            osc_command: 0,
            dcs_command: [0; CSI_LEADER_MAX],
            dcs_commandlen: 0,
            string_initial: false,
            emit_nul: false,
            utf8: false,
        }
    }

    fn set_arg(&mut self, value: impl FnOnce(i64) -> i64) {
        if let Some(arg) = self.args.get_mut(self.argi) {
            *arg = value(*arg);
        }
    }

    /// Adds a digit to the current argument. The C used a `long` and
    /// overflowed silently, so wrap.
    fn csi_digit(&mut self, c: u8) {
        self.set_arg(|a| {
            let a = if a == CSI_ARG_MISSING { 0 } else { a };
            a.wrapping_mul(10).wrapping_add(i64::from(c - b'0'))
        });
    }

    fn do_csi(&mut self, command: u8, cb: &mut impl ParserCallbacks) {
        let argc = self.argi.min(CSI_ARGS_MAX);
        cb.csi(
            &self.leader[..self.leaderlen],
            &self.args[..argc],
            &self.intermed[..self.intermedlen],
            command,
        );
    }

    fn do_escape(&mut self, command: u8, cb: &mut impl ParserCallbacks) {
        let mut seq = [0u8; INTERMED_MAX + 1];
        let len = self.intermedlen;
        seq[..len].copy_from_slice(&self.intermed[..len]);
        seq[len] = command;
        cb.escape(&seq[..=len]);
    }

    fn string_fragment(
        &mut self,
        bytes: &[u8],
        final_: bool,
        terminator: Terminator,
        cb: &mut impl ParserCallbacks,
    ) {
        let frag = StringFragment {
            bytes,
            initial: self.string_initial,
            final_,
            terminator,
        };
        match self.state {
            State::Osc => cb.osc(self.osc_command, frag),
            State::DcsVterm => cb.dcs(&self.dcs_command[..self.dcs_commandlen], frag),
            State::Apc => cb.apc(frag),
            State::Pm => cb.pm(frag),
            State::Sos => cb.sos(frag),
            _ => return,
        }
        self.string_initial = false;
    }

    /// Sends a fragment from `start` (if any) to `end`. A missing start only
    /// happens in states where `string_fragment` reports nothing.
    fn fragment_to(
        &mut self,
        bytes: &[u8],
        start: Option<usize>,
        end: usize,
        final_: bool,
        terminator: Terminator,
        cb: &mut impl ParserCallbacks,
    ) {
        let slice = start.map_or(&[][..], |s| &bytes[s..end]);
        self.string_fragment(slice, final_, terminator, cb);
    }

    /// Reports a new terminal size (`vterm_set_size`). Sizes below 1 are ignored.
    pub fn resize(&mut self, rows: i32, cols: i32, cb: &mut impl ParserCallbacks) {
        if rows < 1 || cols < 1 {
            return;
        }
        cb.resize(rows, cols);
    }

    /// Ends the sequence that made [`Parser::feed`] stop. libvterm leaves the state of a sequence
    /// only after its callback, so what a callback writes is still read in that state.
    pub fn end_sequence(&mut self) {
        self.state = State::Normal;
    }

    /// Parses `bytes` (`vterm_input_write`). Returns how many it consumed when it stopped for
    /// [`ParserCallbacks::pause`]; [`Parser::end_sequence`] comes before the next bytes then.
    pub fn feed(&mut self, bytes: &[u8], cb: &mut impl ParserCallbacks) -> Option<usize> {
        let len = bytes.len();
        let mut string_start: Option<usize> = if self.state >= State::Osc {
            Some(0)
        } else {
            None
        };
        let mut pos = 0;

        while pos < len {
            let mut c = bytes[pos];
            let mut c1_allowed = !self.utf8;

            if c < 0x20 || c == 0x7f {
                if c == 0x00 || c == 0x7f {
                    // NUL, DEL
                    if self.state.is_string() {
                        self.fragment_to(bytes, string_start, pos, false, Terminator::St, cb);
                        string_start = Some(pos + 1);
                    }
                    if self.emit_nul {
                        cb.control(c);
                    }
                    pos += 1;
                    continue;
                }
                if c == 0x18 || c == 0x1a {
                    // CAN, SUB
                    self.in_esc = false;
                    self.state = State::Normal;
                    string_start = None;
                    if self.emit_nul {
                        cb.control(c);
                    }
                    pos += 1;
                    continue;
                } else if c == 0x1b {
                    // ESC
                    self.intermedlen = 0;
                    if !self.state.is_string() {
                        self.state = State::Normal;
                    }
                    self.in_esc = true;
                    pos += 1;
                    continue;
                } else if c == 0x07 && self.state.is_string() {
                    // BEL can stand for ST in a string state.
                } else {
                    // other C0
                    if self.state == State::Sos {
                        pos += 1;
                        continue; // all other C0s are permitted in SOS
                    }
                    if self.state.is_string() {
                        self.fragment_to(bytes, string_start, pos, false, Terminator::St, cb);
                    }
                    cb.control(c);
                    if self.state.is_string() {
                        string_start = Some(pos + 1);
                    }
                    pos += 1;
                    continue;
                }
            } else if !self.in_esc {
                // Fast paths for the common non-control bytes; each does what
                // the state switch below would do.
                match self.state {
                    State::Normal if !(c1_allowed && (0x80..0xa0).contains(&c)) => {
                        // A callback may not consume more than it was given.
                        pos += cb.text(&bytes[pos..]).clamp(1, len - pos);
                        continue;
                    }
                    State::CsiArgs if c.is_ascii_digit() => {
                        self.csi_digit(c);
                        pos += 1;
                        continue;
                    }
                    State::Osc | State::DcsVterm | State::Apc | State::Pm | State::Sos
                        if !(c1_allowed && c == 0x9c) =>
                    {
                        // String body: jump to the next byte that can end or
                        // split the string.
                        pos += bytes[pos..]
                            .iter()
                            .position(|&b| b < 0x20 || b == 0x7f || (c1_allowed && b == 0x9c))
                            .unwrap_or(len - pos);
                        continue;
                    }
                    _ => {}
                }
            }

            let mut string_len = string_start.map_or(0, |s| pos - s);

            if self.in_esc {
                // Hoist an ESC letter into a C1 if we're not in a string mode.
                // Always accept ESC \ == ST even in string mode.
                if self.intermedlen == 0
                    && (0x40..0x60).contains(&c)
                    && (!self.state.is_string() || c == 0x5c)
                {
                    c += 0x40;
                    c1_allowed = true;
                    string_len = string_len.saturating_sub(1);
                    self.in_esc = false;
                } else {
                    string_start = None;
                    self.state = State::Normal;
                }
            }

            let mut state = self.state;
            // `loop` emulates the C switch fallthroughs and the `goto string_state`.
            loop {
                match state {
                    State::CsiLeader => {
                        // Extract leader bytes 0x3c to 0x3f.
                        if (0x3c..=0x3f).contains(&c) {
                            if self.leaderlen < CSI_LEADER_MAX - 1 {
                                self.leader[self.leaderlen] = c;
                                self.leaderlen += 1;
                            }
                            break;
                        }
                        self.argi = 0;
                        self.args[0] = CSI_ARG_MISSING;
                        self.state = State::CsiArgs;
                        state = State::CsiArgs;
                    }
                    State::CsiArgs => {
                        if c.is_ascii_digit() {
                            self.csi_digit(c);
                            break;
                        }
                        if c == b':' {
                            self.set_arg(|a| a | CSI_ARG_FLAG_MORE);
                            c = b';';
                        }
                        if c == b';' {
                            self.argi += 1;
                            self.set_arg(|_| CSI_ARG_MISSING);
                            break;
                        }
                        self.argi += 1;
                        self.intermedlen = 0;
                        self.state = State::CsiIntermed;
                        state = State::CsiIntermed;
                    }
                    State::CsiIntermed => {
                        if is_intermed(c) {
                            if self.intermedlen < INTERMED_MAX - 1 {
                                self.intermed[self.intermedlen] = c;
                                self.intermedlen += 1;
                            }
                            break;
                        } else if (0x40..=0x7e).contains(&c) {
                            self.do_csi(c, cb);
                            if cb.pause() {
                                return Some(pos + 1);
                            }
                        }
                        // else: invalid CSI
                        self.state = State::Normal;
                        string_start = None;
                        break;
                    }
                    State::OscCommand => {
                        // Numerical value of the command. The C `int` wraps.
                        if c.is_ascii_digit() {
                            self.osc_command = if self.osc_command == -1 {
                                0
                            } else {
                                self.osc_command.wrapping_mul(10)
                            };
                            self.osc_command = self.osc_command.wrapping_add(i32::from(c - b'0'));
                            break;
                        }
                        if c == b';' {
                            self.state = State::Osc;
                            string_start = Some(pos + 1);
                            break;
                        }
                        string_start = Some(pos);
                        string_len = 0;
                        self.state = State::Osc;
                        state = State::Osc;
                    }
                    State::DcsCommand => {
                        if self.dcs_commandlen < CSI_LEADER_MAX {
                            self.dcs_command[self.dcs_commandlen] = c;
                            self.dcs_commandlen += 1;
                        }
                        if (0x40..=0x7e).contains(&c) {
                            string_start = Some(pos + 1);
                            self.state = State::DcsVterm;
                        }
                        break;
                    }
                    State::Osc | State::DcsVterm | State::Apc | State::Pm | State::Sos => {
                        if c == 0x07 || (c1_allowed && c == 0x9c) {
                            let terminator = if c == 0x07 {
                                Terminator::Bel
                            } else {
                                Terminator::St
                            };
                            let start = string_start.unwrap_or(pos);
                            self.string_fragment(
                                &bytes[start..start + string_len],
                                true,
                                terminator,
                                cb,
                            );
                            if cb.pause() {
                                return Some(pos + 1);
                            }
                            self.state = State::Normal;
                            string_start = None;
                        }
                        break;
                    }
                    State::Normal => {
                        if self.in_esc {
                            if is_intermed(c) {
                                if self.intermedlen < INTERMED_MAX - 1 {
                                    self.intermed[self.intermedlen] = c;
                                    self.intermedlen += 1;
                                }
                            } else if (0x30..0x7f).contains(&c) {
                                self.do_escape(c, cb);
                                self.in_esc = false;
                                self.state = State::Normal;
                                string_start = None;
                            }
                            // else: unhandled byte in Escape
                            break;
                        }
                        if c1_allowed && (0x80..0xa0).contains(&c) {
                            match c {
                                0x90 => {
                                    // DCS
                                    self.string_initial = true;
                                    self.dcs_commandlen = 0;
                                    self.state = State::DcsCommand;
                                    string_start = None;
                                }
                                0x98 => {
                                    // SOS
                                    self.string_initial = true;
                                    self.state = State::Sos;
                                    string_start = Some(pos + 1);
                                }
                                0x9b => {
                                    // CSI
                                    self.leaderlen = 0;
                                    self.state = State::CsiLeader;
                                    string_start = None;
                                }
                                0x9d => {
                                    // OSC
                                    self.osc_command = -1;
                                    self.string_initial = true;
                                    self.state = State::OscCommand;
                                    string_start = None;
                                }
                                0x9e => {
                                    // PM
                                    self.string_initial = true;
                                    self.state = State::Pm;
                                    string_start = Some(pos + 1);
                                }
                                0x9f => {
                                    // APC
                                    self.string_initial = true;
                                    self.state = State::Apc;
                                    string_start = Some(pos + 1);
                                }
                                _ => cb.control(c),
                            }
                        } else {
                            // A callback may not consume more than it was given.
                            let eaten = cb.text(&bytes[pos..]).clamp(1, len - pos);
                            pos += eaten - 1; // incremented again below
                        }
                        break;
                    }
                }
            }
            pos += 1;
        }

        if let Some(start) = string_start {
            let mut string_len = pos.saturating_sub(start);
            if string_len > 0 {
                if self.in_esc {
                    string_len -= 1;
                }
                self.string_fragment(&bytes[start..start + string_len], false, Terminator::St, cb);
            }
        }
        None
    }
}

fn is_intermed(c: u8) -> bool {
    (0x20..=0x2f).contains(&c)
}
