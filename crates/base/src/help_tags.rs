//! The tags files that `:helptags` makes from the texts in a help directory.

/// The longest line that is searched for tags; the rest of a longer one is left out.
const LINE_MAX: usize = 1024;
/// The entry that names the encoding for older editors starts with this and is written as it is.
const HEADER: &[u8] = b"help-tags\t";

/// The language of a help file from its name: `en` for `.txt`, `xx` for `.xxx` with an `x` at the end.
pub fn file_language(path: &[u8]) -> Option<[u8; 2]> {
    let (name, extension) = path.split_last_chunk::<4>()?;
    if name.is_empty() {
        return None;
    }
    match extension.map(|byte| byte.to_ascii_lowercase()) {
        [b'.', b't', b'x', b't'] => Some(*b"en"),
        [b'.', a, b, b'x'] if a.is_ascii_alphabetic() && b.is_ascii_alphabetic() => Some([a, b]),
        _ => None,
    }
}

/// The languages of the help files `paths`, in the order of their first file.
pub fn languages<'a>(paths: impl IntoIterator<Item = &'a [u8]>) -> Vec<[u8; 2]> {
    let mut found = Vec::new();
    for language in paths.into_iter().filter_map(file_language) {
        if !found.contains(&language) {
            found.push(language);
        }
    }
    found
}

/// The name of the tags file for `language`, and the extension of the texts it is made from.
pub fn file_names(language: [u8; 2]) -> (Vec<u8>, [u8; 4]) {
    if language == *b"en" {
        return (b"tags".to_vec(), *b".txt");
    }
    let [a, b] = language;
    ([b"tags-", &language[..]].concat(), [b'.', a, b, b'x'])
}

/// The argument of `:helptags` behind `++t`, when it starts with that.
pub fn after_add_flag(argument: &[u8]) -> Option<&[u8]> {
    let rest = argument.strip_prefix(b"++t")?;
    let blanks = rest.iter().take_while(|&&byte| is_blank(byte)).count();
    (blanks > 0).then(|| &rest[blanks..])
}

fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// The lines of a help file, each with its line end, up to a NUL or the longest length.
pub fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    text.split_inclusive(|&byte| byte == b'\n').map(|line| {
        let line = &line[..line.len().min(LINE_MAX)];
        memchr::memchr(0, line).map_or(line, |end| &line[..end])
    })
}

/// Finds the tags in the lines of one help file.
#[derive(Default)]
struct Scanner {
    /// The lines belong to an example, which has no tags.
    in_example: bool,
}

impl Scanner {
    /// Calls `found` with every tag in `line`.
    fn scan<'a>(&mut self, line: &'a [u8], mut found: impl FnMut(&'a [u8])) {
        if self.in_example {
            // An example ends at the first line that does not start with a blank.
            if matches!(line.first(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
                return;
            }
            self.in_example = false;
        }
        let mut has_tags = false;
        let mut star = memchr::memchr(b'*', line);
        while let Some(start) = star {
            let Some(end) = memchr::memchr(b'*', &line[start + 1..]).map(|at| start + 1 + at)
            else {
                break;
            };
            star = Some(end);
            if is_tag(line, start, end) {
                found(&line[start + 1..end]);
                has_tags = true;
                star = memchr::memchr(b'*', &line[end + 1..]).map(|at| end + 1 + at);
            }
        }
        // nvim ends the line at the first tag, so an example cannot start behind one.
        self.in_example = !has_tags && starts_example(line);
    }
}

/// Whether the stars at `start` and `end` enclose a tag: a word of its own without blanks and bars.
fn is_tag(line: &[u8], start: usize, end: usize) -> bool {
    let tag = &line[start + 1..end];
    !tag.is_empty()
        && !tag.iter().any(|byte| matches!(byte, b' ' | b'\t' | b'|'))
        && (start == 0 || is_blank(line[start - 1]))
        && matches!(line.get(end + 1), None | Some(b' ' | b'\t' | b'\n' | b'\r'))
}

/// Whether `line` ends in a `>`, or in `>` and a language, that starts an example.
fn starts_example(line: &[u8]) -> bool {
    let Some(text) = line.strip_suffix(b"\n") else {
        return false;
    };
    let language = text
        .iter()
        .rev()
        .take_while(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        .count();
    matches!(text[..text.len() - language], [b'>'] | [.., b' ', b'>'])
}

/// The tags of the help files of one language.
#[derive(Default)]
pub struct TagList {
    /// A tag, a tab and the file it is in; or the header.
    entries: Vec<Vec<u8>>,
}

impl TagList {
    /// Adds the tag for the tags file itself.
    pub fn add_header(&mut self, tags_file: &[u8]) {
        self.entries.push([HEADER, tags_file, b"\t1\n"].concat());
    }

    /// Adds the tags in `lines`, the lines of the help file `name`.
    pub fn add_file<'a>(&mut self, name: &[u8], lines: impl Iterator<Item = &'a [u8]>) {
        let mut scanner = Scanner::default();
        for line in lines {
            scanner.scan(line, |tag| {
                self.entries.push([tag, b"\t", name].concat());
            });
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn sort(&mut self) {
        self.entries.sort_unstable();
    }

    /// The tags of a sorted list that the entry before them has too, each with its file.
    pub fn duplicates(&self) -> impl Iterator<Item = (&[u8], &[u8])> {
        self.entries.windows(2).filter_map(|pair| {
            let tab = memchr::memchr(b'\t', &pair[1])?;
            (pair[0].get(..=tab) == Some(&pair[1][..=tab]))
                .then(|| (&pair[1][..tab], &pair[1][tab + 1..]))
        })
    }

    /// The text of the tags file.
    pub fn to_text(&self) -> Vec<u8> {
        let mut text =
            Vec::with_capacity(self.entries.iter().map(|entry| 2 * entry.len() + 5).sum());
        for entry in &self.entries {
            text.extend_from_slice(entry);
            if entry.starts_with(HEADER) {
                continue;
            }
            text.extend_from_slice(b"\t/*");
            for &byte in entry.iter().take_while(|&&byte| byte != b'\t') {
                if matches!(byte, b'\\' | b'/') {
                    text.push(b'\\');
                }
                text.push(byte);
            }
            text.extend_from_slice(b"*\n");
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(text: &[u8]) -> Vec<String> {
        let mut list = TagList::default();
        list.add_file(b"a.txt", lines(text));
        let name =
            |entry: &Vec<u8>| String::from_utf8_lossy(&entry[..entry.len() - 6]).into_owned();
        list.entries.iter().map(name).collect()
    }

    #[test]
    fn the_language_comes_from_the_extension() {
        assert_eq!(file_language(b"doc/help.txt"), Some(*b"en"));
        assert_eq!(file_language(b"doc/help.TXT"), Some(*b"en"));
        assert_eq!(file_language(b"doc/help.FRX"), Some(*b"fr"));
        for path in [&b".txt"[..], b"help.1xx", b"help.md", b"txt", b"help.fry"] {
            assert_eq!(file_language(path), None);
        }
        let paths = [
            &b"a.txt"[..],
            b"a.dex",
            b"b.txt",
            b"c.md",
            b"c.frx",
            b"d.dex",
        ];
        assert_eq!(languages(paths), [*b"en", *b"de", *b"fr"]);
        assert_eq!(file_names(*b"en"), (b"tags".to_vec(), *b".txt"));
        assert_eq!(file_names(*b"ja"), (b"tags-ja".to_vec(), *b".jax"));
    }

    #[test]
    fn the_add_flag_needs_a_blank() {
        assert_eq!(after_add_flag(b"++t \tdoc"), Some(&b"doc"[..]));
        assert_eq!(after_add_flag(b"++t "), Some(&b""[..]));
        for argument in [&b"++t"[..], b"++tdoc", b"+t doc", b"doc", b""] {
            assert_eq!(after_add_flag(argument), None);
        }
    }

    #[test]
    fn a_tag_is_a_word_between_stars() {
        assert_eq!(tags(b"*a* *b-c*\tx *d*\r\n"), ["a", "b-c", "d"]);
        assert_eq!(tags(b"x*a* *a b* *a|b* ** *c*x *d*"), ["d"]);
        // The star that ends no tag may start one.
        assert_eq!(tags(b"*a b *c*\n"), ["c"]);
        assert_eq!(tags(b"*open"), Vec::<String>::new());
    }

    #[test]
    fn examples_have_no_tags() {
        assert_eq!(tags(b"text >\n *a*\n\n\t*b*\n*c*\n *d*\n"), ["c", "d"]);
        assert_eq!(tags(b"text >lua\n *a*\n<*b*\n"), Vec::<String>::new());
        assert_eq!(tags(b">vim9\n *a*\n< *b*\n"), ["b"]);
        assert_eq!(tags(b"text>\n *a*\n"), ["a"]);
        assert_eq!(tags(b"*x* >\n *a*\n"), ["x", "a"]);
        assert_eq!(tags(b"no end >"), Vec::<String>::new());
    }

    #[test]
    fn long_lines_and_lines_with_a_nul_are_cut() {
        let long = [&[b'x'; LINE_MAX - 3][..], b" *a* *b*\n*c*\n"].concat();
        assert_eq!(tags(&long), ["c"]);
        assert_eq!(tags(b"*a* \0 *b*\n*c*\n"), ["a", "c"]);
        let full = [&[b'x'; LINE_MAX - 1][..], b"\n"].concat();
        assert_eq!(
            lines(&full).map(<[u8]>::len).collect::<Vec<_>>(),
            [LINE_MAX]
        );
    }

    #[test]
    fn the_file_is_sorted_and_escaped() {
        let mut list = TagList::default();
        assert!(list.is_empty());
        list.add_header(b"tags");
        list.add_file(b"b.txt", lines(b"*x/y* *a\\b* *same*\n"));
        list.add_file(b"a.txt", lines(b"*same* *same2*\n"));
        list.sort();
        assert_eq!(
            list.duplicates().collect::<Vec<_>>(),
            [(&b"same"[..], &b"b.txt"[..])]
        );
        let text = String::from_utf8(list.to_text()).unwrap();
        assert_eq!(
            text,
            "a\\b\tb.txt\t/*a\\\\b*\nhelp-tags\ttags\t1\nsame\ta.txt\t/*same*\nsame\tb.txt\t/*same*\n\
             same2\ta.txt\t/*same2*\nx/y\tb.txt\t/*x\\/y*\n"
        );
    }
}
