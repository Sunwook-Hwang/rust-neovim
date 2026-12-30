//! The records of an undo file: the buffer, the steps with their entries, the changes of the marks.
use super::{io::*, lines::SavedLines, retired, *};
use reovim_base::{Mark, MarkView};

/// Writes a splice or a move; an undo file has no record for saved mark positions.
pub fn serialize_extmark(stream: &mut UndoWriter, extmark: UndoObject) -> bool {
    let Some((kind, record)) = extmark.to_file() else {
        return true;
    };
    stream.write_i64(i64::from(ENTRY_MAGIC), 2);
    stream.write_i64(i64::from(kind), 4);
    stream.write_bytes(&record)
}

/// Reads a splice or a move, returning `None` on an invalid kind or at the end of the file.
pub fn decode_extmark(stream: &mut UndoReader) -> Option<UndoObject> {
    let kind = stream.read_i32(NumberWidth::U32);
    UndoObject::from_file(kind, |record| stream.read_exact_or_zero(record))
}

/// Reads the TLV extra-fields section of an undo header, returning `Some(save_number)` or `None`
/// if the stream is truncated before the zero terminator.
pub fn read_header_extra_fields(stream: &mut UndoReader) -> Option<i32> {
    let mut save_number = 0;
    loop {
        let mut len = stream.read_i32(NumberWidth::U8);
        if len == -1 {
            return None;
        }
        if len == 0 {
            return Some(save_number);
        }
        if stream.read_i32(NumberWidth::U8) == 1 {
            save_number = stream.read_i32(NumberWidth::U32);
        } else {
            while {
                len -= 1;
                len >= 0
            } {
                stream.read_i32(NumberWidth::U8);
            }
        }
    }
}

pub fn serialize_buffer(b: &mut UndoWriter, buf: LiveBuffer<'_>, hash: &[u8; 32]) -> bool {
    if !b.write_bytes(&MAGIC) {
        return false;
    }
    b.write_i64(i64::from(VERSION), 2);
    if !b.write_bytes(hash) {
        return false;
    }
    let line_count = buf.line_count();
    let saved_line_bytes = buf.read_cstr_bytes(buf::U_LINE_PTR);
    let u_line_lnum = buf.read(buf::U_LINE_LNUM);
    let u_line_colnr = buf.read(buf::U_LINE_COLNR);
    let head_seqs = with_steps(|steps| {
        [buf::U_OLDHEAD, buf::U_NEWHEAD, buf::U_CURHEAD]
            .map(|head| steps.get(buf.read(head)).map(|header| header.sequence))
    });
    let numhead = buf.read(buf::U_NUMHEAD);
    let seq_last = buf.read(buf::U_SEQ_LAST);
    let seq_cur = buf.read(buf::U_SEQ_CUR);
    let time_cur = buf.read(buf::U_TIME_CUR);
    let save_nr_last = buf.read(buf::U_SAVE_NR_LAST);
    b.write_i64(i64::from(line_count), 4);
    b.write_i64(saved_line_bytes.len() as i64, 4);
    if !saved_line_bytes.is_empty() && !b.write_bytes(&saved_line_bytes) {
        return false;
    }
    b.write_i64(i64::from(u_line_lnum), 4);
    b.write_i64(i64::from(u_line_colnr), 4);
    for seq in head_seqs {
        b.write_header_sequence(seq);
    }
    for n in [numhead, seq_last, seq_cur] {
        b.write_i64(i64::from(n), 4);
    }
    b.write_i64(time_cur, 8);
    b.write_i64(4, 1);
    b.write_i64(1, 1);
    b.write_i64(i64::from(save_nr_last), 4);
    b.write_i64(0, 1);
    true
}

fn serialize_entry(b: &mut UndoWriter, e: &Entry) -> bool {
    for n in [e.top, e.bottom, e.line_count, e.size()] {
        b.write_i64(i64::from(n), 4);
    }
    for line in e.lines.iter() {
        let bytes = line.to_bytes();
        if !b.write_i64(bytes.len() as i64, 4) || !b.write_bytes(bytes) {
            return false;
        }
    }
    true
}

/// Reads the `count` saved lines of an entry. A line that cannot be read ends the list early, so
/// memory grows with what the file holds, never with a count it claims.
fn read_entry_lines(b: &mut UndoReader, count: i32, name: &CStr) -> SavedLines {
    let mut lines = SavedLines::default();
    while lines.len() < count as usize {
        let len = b.read_i32(NumberWidth::U32);
        if len < 0 {
            super::file::reovim_undo_corruption(c"line length", name);
            break;
        }
        let Some(line) = b.read_text(len as usize) else {
            break;
        };
        lines.push(line, 1);
    }
    lines.finish();
    lines
}

/// Reads one entry; `None` when a saved line cannot be read. `name` labels corruption reports.
fn unserialize_entry(b: &mut UndoReader, name: &CStr) -> Option<Entry> {
    let [top, bottom, line_count, count] = [(); 4].map(|()| b.read_i32(NumberWidth::U32));
    if count < 0 {
        // nvim asks for a first line all the same, and only its length can be reported.
        if b.read_i32(NumberWidth::U32) < 0 {
            super::file::reovim_undo_corruption(c"line length", name);
        }
        return None;
    }
    let lines = read_entry_lines(b, count, name);
    (lines.len() == count as usize).then_some(Entry {
        top,
        bottom,
        line_count,
        lines,
    })
}

/// Writes the step `e`, whose neighbours are looked up in `steps`.
pub(crate) fn serialize_header(b: &mut UndoWriter, steps: &Steps, e: &Header) -> bool {
    if !b.write_i64(i64::from(HEADER_MAGIC), 2) {
        return false;
    }
    for link in [e.next, e.previous, e.alternate, e.alternate_previous] {
        b.write_header_sequence(steps.get(link).map(|to| to.sequence));
    }
    b.write_i64(i64::from(e.sequence), 4);
    b.serialize_position(e.cursor);
    b.write_i64(i64::from(e.cursor_column), 4);
    b.write_i64(i64::from(e.flags), 2);
    for at in 0..26 {
        let mark = e.marks.as_ref().map(|marks| marks[at].position);
        b.serialize_position(mark.unwrap_or_default());
    }
    b.serialize_visual(e.visual);
    b.write_i64(e.time, 8);
    b.write_i64(4, 1);
    b.write_i64(1, 1);
    b.write_i64(i64::from(e.save_number), 4);
    b.write_i64(0, 1);
    for entry in e.entries.iter().rev() {
        b.write_i64(i64::from(ENTRY_MAGIC), 2);
        if !serialize_entry(b, entry) {
            return false;
        }
    }
    b.write_i64(i64::from(ENTRY_END_MAGIC), 2);
    for &extmark in &e.extmarks {
        if !serialize_extmark(b, extmark) {
            return false;
        }
    }
    b.write_i64(i64::from(ENTRY_END_MAGIC), 2);
    true
}

/// A step as the file has it: its neighbours are the numbers of `next`, `previous`, `alternate` and
/// `alternate_previous`, and no link of `header` is set.
pub struct ReadStep {
    pub header: Header,
    pub neighbours: [i32; 4],
}

/// Reads one step with its entries and notes about marks; `None` on a damaged one. `name` labels
/// corruption reports.
pub fn unserialize_header(b: &mut UndoReader, name: &CStr) -> Option<ReadStep> {
    let damaged = |tag| {
        super::file::reovim_undo_corruption(tag, name);
        None
    };
    let neighbours = [(); 4].map(|()| b.read_i32(NumberWidth::U32));
    let mut header = Header {
        sequence: b.read_i32(NumberWidth::U32),
        ..Header::default()
    };
    if header.sequence <= 0 {
        return damaged(c"uh_seq");
    }
    header.cursor = b.unserialize_position();
    header.cursor_column = b.read_i32(NumberWidth::U32);
    header.flags = b.read_i32(NumberWidth::U16);
    header.marks = unserialize_marks(b);
    header.visual = b.unserialize_visual();
    header.time = b.read_number(NumberWidth::I64Time);
    let Some(save_number) = read_header_extra_fields(b) else {
        return damaged(c"truncated");
    };
    header.save_number = save_number;
    let mut marker = b.read_i32(NumberWidth::U16);
    while marker == ENTRY_MAGIC {
        header.push_entry(unserialize_entry(b, name)?);
        marker = b.read_i32(NumberWidth::U16);
    }
    if marker != ENTRY_END_MAGIC {
        return damaged(c"entry end");
    }
    // The file begins with the entry that was saved last.
    header.entries.reverse();
    marker = b.read_i32(NumberWidth::U16);
    while marker == ENTRY_MAGIC {
        header.extmarks.push(decode_extmark(b)?);
        marker = b.read_i32(NumberWidth::U16);
    }
    if marker != ENTRY_END_MAGIC {
        return damaged(c"entry end");
    }
    Some(ReadStep { header, neighbours })
}

/// Reads the positions of `'a` to `'z`; `None` when none of them was set.
fn unserialize_marks(b: &mut UndoReader) -> Option<Box<[Mark; 26]>> {
    let positions = [(); 26].map(|()| b.unserialize_position());
    let timestamp = retired::os_time();
    let is_set = |at: &Position| at.line != 0 || at.col != 0 || at.extra != 0;
    positions.iter().any(is_set).then(|| {
        Box::new(positions.map(|position| Mark {
            position,
            number: 0,
            timestamp,
            view: MarkView {
                top_offset: 0,
                skipcol: 0,
            },
            additional: ptr::null_mut(),
        }))
    })
}
