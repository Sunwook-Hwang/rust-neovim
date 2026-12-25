//! The text of a command line, for the crates that read what was entered.

/// What was entered on a command line, moved out of its record.
pub struct EnteredText {
    text: Vec<u8>,
}

impl EnteredText {
    /// The text in `buffer`, up to its first NUL.
    pub fn new(mut buffer: Vec<u8>) -> Self {
        if let Some(end) = buffer.iter().position(|&byte| byte == 0) {
            buffer.truncate(end);
        }
        Self { text: buffer }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn bytes(&self) -> &[u8] {
        &self.text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entered_text_ends_at_the_first_nul() {
        let text = EnteredText::new(b"1+1\0rest\0".to_vec());
        assert!(text.bytes() == b"1+1");
        assert!(!text.is_empty());
        assert!(EnteredText::new(b"\0\0".to_vec()).is_empty());
        assert_eq!(EnteredText::new(Vec::new()).bytes().len(), 0);
    }
}
