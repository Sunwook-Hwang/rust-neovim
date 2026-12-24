//! The index of an option in the option table, by name.

mod data;

/// The index of the option with the full or short name `name`, -1 if there is none.
#[inline]
pub fn find(name: &[u8]) -> i32 {
    data::find(name)
}
#[inline]
fn find_fixed<const LENGTH: usize>(name: &[u8], range: core::ops::Range<usize>) -> i32 {
    for &(candidate, index) in &data::ENTRIES[range] {
        let equal = if LENGTH <= 4 {
            // Generated short-name buckets already prove the final byte.
            name[..LENGTH - 1] == candidate[..LENGTH - 1]
        } else {
            name[..LENGTH] == candidate[..LENGTH]
        };
        if equal {
            return index;
        }
    }
    -1
}

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    fn names() {
        assert_eq!(find(b"ea"), find(b"equalalways"));
        assert_eq!(find(b"spc"), find(b"spellcapcheck"));
        assert_ne!(find(b"ea"), -1);
        for unknown in [
            &b""[..],
            b"e",
            b"nosuchoption",
            b"EA",
            b"ea\0",
            &[b'a'; 18],
            &[b'a'; 40],
        ] {
            assert_eq!(find(unknown), -1, "{unknown:?}");
        }
    }
}
