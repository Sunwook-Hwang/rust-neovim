//! Pure-Rust build-time generator for compact `utf8proc` Unicode tables.
//!
//! Reads `crates/base/data/utf8proc_2_11_3.bin` (pinned to utf8proc 2.11.3 / Unicode 17.0.0)
//! and emits `OUT_DIR/utf8proc_stage1.bin`, `OUT_DIR/utf8proc_stage2.bin`, and
//! `OUT_DIR/utf8proc_tables.rs` for zero-unsafe, O(1) two-level lookups shared by
//! U1 (`get_property` / `category`), U2 (`grapheme_break_stateful`), and U3 (case mapping/folding).

use std::{fmt::Write as _, fs, path::Path};

const MAGIC: &[u8; 4] = b"U8P1";
const STAGE1_LEN: usize = 0x110000 / 256; // 4352 pages of 256 codepoints

fn read_u16(buf: &[u8], pos: &mut usize) -> u16 {
    let val = u16::from_le_bytes(buf[*pos..*pos + 2].try_into().expect("u16"));
    *pos += 2;
    val
}

fn read_u32(buf: &[u8], pos: &mut usize) -> u32 {
    let val = u32::from_le_bytes(buf[*pos..*pos + 4].try_into().expect("u32"));
    *pos += 4;
    val
}

pub fn generate_utf8proc_tables(data_path: &Path, out_dir: &Path) {
    let data = fs::read(data_path).unwrap_or_else(|e| panic!("read {}: {e}", data_path.display()));
    assert!(
        data.len() >= 24 && &data[0..4] == MAGIC,
        "invalid U8P1 header"
    );

    let mut pos = 4;
    let ver = (data[pos], data[pos + 1], data[pos + 2]);
    pos += 4;
    let uver = (data[pos], data[pos + 1], data[pos + 2]);
    pos += 4;
    let prop_count = read_u16(&data, &mut pos) as usize;
    let page_count = read_u16(&data, &mut pos) as usize;
    let case_count = read_u32(&data, &mut pos) as usize;
    let casefold_seq_len = read_u32(&data, &mut pos) as usize;

    let props_bytes = prop_count * 8;
    let stage1_bytes = STAGE1_LEN;
    let stage2_bytes = page_count * 256;
    let case_bytes = case_count * 16;
    let seq_bytes = casefold_seq_len * 4;
    let expected_len = pos + props_bytes + stage1_bytes + stage2_bytes + case_bytes + seq_bytes;
    assert_eq!(data.len(), expected_len, "utf8proc binary size mismatch");

    let mut code = String::with_capacity(64 * 1024);
    writeln!(
        code,
        "pub const UTF8PROC_VERSION: &str = \"{}.{}.{}\";",
        ver.0, ver.1, ver.2
    )
    .unwrap();
    writeln!(
        code,
        "pub const UTF8PROC_UNICODE_VERSION: &str = \"{}.{}.{}\";",
        uver.0, uver.1, uver.2
    )
    .unwrap();

    assert!(prop_count <= 256, "prop_count exceeds 256: {prop_count}");
    // Pad PROPERTIES to 256 entries so indexing by a u8 from STAGE2 is unconditionally in-bounds.
    let mut default_prop = (0u8, 0u8, 0u8, 0u8, 0u8);
    writeln!(code, "pub(crate) static PROPERTIES: [Property; 256] = [").unwrap();
    for idx in 0..prop_count {
        let cat = data[pos];
        let ccc = data[pos + 1];
        let bidi = data[pos + 2];
        let f0 = data[pos + 3];
        let f1 = data[pos + 4];
        if idx == 0 {
            default_prop = (cat, ccc, bidi, f0, f1);
        }
        pos += 8;
        writeln!(
            code,
            "    Property {{ category: {cat}, combining_class: {ccc}, bidi_class: {bidi}, flags0: {f0}, flags1: {f1} }},"
        )
        .unwrap();
    }
    for _ in prop_count..256 {
        let (cat, ccc, bidi, f0, f1) = default_prop;
        writeln!(
            code,
            "    Property {{ category: {cat}, combining_class: {ccc}, bidi_class: {bidi}, flags0: {f0}, flags1: {f1} }},"
        )
        .unwrap();
    }
    code.push_str("];\n");

    let stage1_file = out_dir.join("utf8proc_stage1.bin");
    fs::write(&stage1_file, &data[pos..pos + stage1_bytes]).expect("write utf8proc_stage1.bin");
    pos += stage1_bytes;

    let stage2_file = out_dir.join("utf8proc_stage2.bin");
    fs::write(&stage2_file, &data[pos..pos + stage2_bytes]).expect("write utf8proc_stage2.bin");
    pos += stage2_bytes;

    writeln!(
        code,
        "pub(crate) static STAGE1: [u8; {STAGE1_LEN}] = *include_bytes!({:?});",
        stage1_file.display().to_string()
    )
    .unwrap();
    writeln!(
        code,
        "pub(crate) static STAGE2: [u8; {stage2_bytes}] = *include_bytes!({:?});",
        stage2_file.display().to_string()
    )
    .unwrap();

    writeln!(
        code,
        "#[allow(dead_code)]\npub(crate) static CASE_RECORDS: [CaseRecord; {case_count}] = ["
    )
    .unwrap();
    // Page 0 of `case_pages` is the one of all pages without a record.
    let mut page_of = Vec::new();
    let mut case_pages = vec![([0u64; 4], [0usize; 4])];
    for number in 0..case_count {
        let cp = read_u32(&data, &mut pos);
        let (page, word) = ((cp >> 8) as usize, (cp >> 6) as usize & 3);
        if page_of.len() <= page {
            page_of.resize(page, 0);
            page_of.push(case_pages.len());
            case_pages.push(([0; 4], [0; 4]));
        }
        let (present, first) = case_pages.last_mut().unwrap();
        if present[word] == 0 {
            first[word] = number;
        }
        present[word] |= 1 << (cp & 63);
        let tolower = read_u32(&data, &mut pos);
        let toupper = read_u32(&data, &mut pos);
        let casefold_packed = read_u32(&data, &mut pos);
        writeln!(
            code,
            "    CaseRecord {{ cp: {cp}, tolower: {tolower}, toupper: {toupper}, casefold_packed: {casefold_packed} }},"
        )
        .unwrap();
    }
    code.push_str("];\n");
    writeln!(
        code,
        "static CASE_PAGE_OF: [u8; {}] = {page_of:?};\nstatic CASE_PAGES: [CasePage; {}] = [",
        page_of.len(),
        case_pages.len()
    )
    .unwrap();
    for (present, first) in case_pages {
        writeln!(
            code,
            "    CasePage {{ present: {present:?}, first: {first:?} }},"
        )
        .unwrap();
    }
    code.push_str("];\n");

    writeln!(
        code,
        "#[allow(dead_code)]\npub(crate) static CASEFOLD_SEQS: [u32; {casefold_seq_len}] = ["
    )
    .unwrap();
    for i in 0..casefold_seq_len {
        let cp = read_u32(&data, &mut pos);
        if i % 12 == 0 {
            code.push_str("    ");
        }
        write!(code, "{cp}, ").unwrap();
        if i % 12 == 11 || i + 1 == casefold_seq_len {
            code.push('\n');
        }
    }
    code.push_str("];\n");

    assert_eq!(pos, data.len());
    fs::write(out_dir.join("utf8proc_tables.rs"), code).expect("write utf8proc_tables.rs");
}
