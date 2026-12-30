//! Lines of bytes for the files in the state folder.
//!
//! A line is a checksum and the fields, with tabs between them. Without its end or with a wrong checksum (the writer
//! was killed, the disk was full) it is none.

use crate::project::fnv1a;

/// The fields of one line.
pub(crate) type Record = Vec<Vec<u8>>;

/// Adds the line of `record` to `out`.
pub(crate) fn encode(record: &Record, out: &mut Vec<u8>) {
    let mut line = Vec::new();
    for field in record {
        line.push(b'\t');
        for &byte in field {
            match byte {
                b'\t' => line.extend(b"\\t"),
                b'\n' => line.extend(b"\\n"),
                b'\\' => line.extend(b"\\\\"),
                _ => line.push(byte),
            }
        }
    }
    out.extend(format!("{:016x}", fnv1a(&line)).bytes());
    out.append(&mut line);
    out.push(b'\n');
}

/// The records of all lines that are whole.
pub(crate) fn decode(bytes: &[u8]) -> Vec<Record> {
    let whole = bytes
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(0, |end| end + 1);
    bytes[..whole]
        .split(|&byte| byte == b'\n')
        .filter_map(decode_line)
        .collect()
}

fn decode_line(line: &[u8]) -> Option<Record> {
    let (sum, fields) = line.split_at_checked(16)?;
    if format!("{:016x}", fnv1a(fields)).as_bytes() != sum {
        return None;
    }
    let fields = fields.strip_prefix(b"\t")?.split(|&byte| byte == b'\t');
    Some(fields.map(plain).collect())
}

/// `field` as it was before [`encode`].
fn plain(field: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(field.len());
    let mut bytes = field.iter();
    while let Some(&byte) = bytes.next() {
        out.push(match byte {
            b'\\' => match bytes.next() {
                Some(b't') => b'\t',
                Some(b'n') => b'\n',
                Some(&other) => other,
                None => b'\\',
            },
            _ => byte,
        });
    }
    out
}
