//! Hierarchical Tree-sitter `LanguageTree` model for regions, injections, and invalidation.

use std::collections::BTreeMap;

use crate::script::native::{BufUpdateEvent, NativeAttach, NativeResult};

/// 0-indexed `(row, col)` position in a buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Point {
    pub row: u32,
    pub col: u32,
}

impl Point {
    pub const fn new(row: u32, col: u32) -> Self {
        Self { row, col }
    }
}

/// 6-component range with 2D points and byte offsets matching Tree-sitter `TSRange`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ByteRange {
    pub start_row: u32,
    pub start_col: u32,
    pub start_byte: u32,
    pub end_row: u32,
    pub end_col: u32,
    pub end_byte: u32,
}

impl ByteRange {
    pub const fn new(
        start_row: u32,
        start_col: u32,
        start_byte: u32,
        end_row: u32,
        end_col: u32,
        end_byte: u32,
    ) -> Self {
        Self {
            start_row,
            start_col,
            start_byte,
            end_row,
            end_col,
            end_byte,
        }
    }

    pub const fn start_point(&self) -> Point {
        Point::new(self.start_row, self.start_col)
    }

    pub const fn end_point(&self) -> Point {
        Point::new(self.end_row, self.end_col)
    }

    pub const fn is_empty(&self) -> bool {
        self.start_byte >= self.end_byte
            && self.start_row == self.end_row
            && self.start_col >= self.end_col
    }

    /// Returns true if `self` completely contains `(start_row, start_col)..(end_row, end_col)`.
    pub fn contains_points(
        &self,
        start_row: u32,
        start_col: u32,
        end_row: u32,
        end_col: u32,
    ) -> bool {
        let query_start = Point::new(start_row, start_col);
        let query_end = Point::new(end_row, end_col);
        self.start_point() <= query_start && query_end <= self.end_point()
    }

    /// Returns true if `self` overlaps `[start_byte, end_byte)` (or touches an insertion at `start_byte`).
    pub const fn affected_by_edit(&self, edit_start_byte: u32, edit_old_end_byte: u32) -> bool {
        if edit_start_byte == edit_old_end_byte {
            // Pure insertion affects ranges containing or following the insertion point.
            self.end_byte >= edit_start_byte
        } else {
            self.end_byte > edit_start_byte
        }
    }
}

/// Incremental buffer edit descriptor matching Tree-sitter `TSInputEdit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputEdit {
    pub start_byte: u32,
    pub old_end_byte: u32,
    pub new_end_byte: u32,
    pub start_point: Point,
    pub old_end_point: Point,
    pub new_end_point: Point,
}

/// Specification for an injected child language region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InjectionSpec {
    pub lang: String,
    pub range: ByteRange,
    pub combined: bool,
    pub include_children: bool,
}

/// Pure-Rust hierarchical parser tree model owning a root language, included
/// regions, child injection trees, validity range, and monotonic revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageTree {
    lang: String,
    source: i32,
    included_regions: Vec<Vec<ByteRange>>,
    children: BTreeMap<String, LanguageTree>,
    valid_range: Option<(u32, u32)>,
    revision: u64,
    destroyed: bool,
}

impl LanguageTree {
    /// Creates a new `LanguageTree` for buffer `bufnr` and root `lang`.
    pub fn new(bufnr: i32, lang: impl Into<String>) -> Self {
        Self {
            lang: lang.into(),
            source: bufnr,
            included_regions: Vec::new(),
            children: BTreeMap::new(),
            valid_range: None,
            revision: 0,
            destroyed: false,
        }
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn source(&self) -> i32 {
        self.source
    }

    pub fn children(&self) -> &BTreeMap<String, LanguageTree> {
        &self.children
    }

    pub fn children_mut(&mut self) -> &mut BTreeMap<String, LanguageTree> {
        &mut self.children
    }

    pub fn included_regions(&self) -> &[Vec<ByteRange>] {
        &self.included_regions
    }

    pub fn valid_range(&self) -> Option<(u32, u32)> {
        self.valid_range
    }

    pub fn set_valid_range(&mut self, range: Option<(u32, u32)>) {
        self.valid_range = range;
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_valid(&self) -> bool {
        self.valid_range.is_some()
    }

    pub fn is_destroyed(&self) -> bool {
        self.destroyed
    }

    /// Replaces this tree's included regions. If the regions changed, invalidates
    /// the tree and increments its revision.
    pub fn set_included_regions(&mut self, regions: Vec<Vec<ByteRange>>) {
        if self.included_regions != regions {
            self.included_regions = regions;
            self.valid_range = None;
            self.revision = self.revision.saturating_add(1);
        }
    }

    /// Records a buffer byte edit, invalidating the root tree and any child
    /// injection trees whose regions overlap or follow the edit.
    pub fn on_bytes(&mut self, edit: &InputEdit) {
        if self.destroyed {
            return;
        }
        self.valid_range = None;
        self.revision = self.revision.saturating_add(1);

        for child in self.children.values_mut() {
            let child_affected = child.included_regions.is_empty()
                || child.included_regions.iter().any(|region| {
                    region
                        .iter()
                        .any(|r| r.affected_by_edit(edit.start_byte, edit.old_end_byte))
                });
            if child_affected {
                child.on_bytes(edit);
            }
        }
    }

    /// Synchronizes child injection trees from `specs`:
    /// - `combined == true` groups all combined ranges for a language into a single region.
    /// - `combined == false` creates one single-range region per injection spec.
    /// - Creates missing child trees, updates existing ones, and prunes removed languages.
    pub fn apply_injections(&mut self, specs: &[InjectionSpec]) {
        let mut grouped_combined: BTreeMap<String, Vec<ByteRange>> = BTreeMap::new();
        let mut grouped_separate: BTreeMap<String, Vec<Vec<ByteRange>>> = BTreeMap::new();

        for spec in specs {
            if spec.lang.is_empty() {
                continue;
            }
            if spec.combined {
                grouped_combined
                    .entry(spec.lang.clone())
                    .or_default()
                    .push(spec.range);
            } else {
                grouped_separate
                    .entry(spec.lang.clone())
                    .or_default()
                    .push(vec![spec.range]);
            }
        }

        let mut desired: BTreeMap<String, Vec<Vec<ByteRange>>> = BTreeMap::new();
        for (lang, mut ranges) in grouped_combined {
            ranges.sort_unstable_by_key(|r| (r.start_byte, r.end_byte));
            desired.entry(lang).or_default().push(ranges);
        }
        for (lang, regions) in grouped_separate {
            desired.entry(lang).or_default().extend(regions);
        }

        self.children.retain(|lang, _| desired.contains_key(lang));

        for (lang, regions) in desired {
            let child = self
                .children
                .entry(lang.clone())
                .or_insert_with(|| LanguageTree::new(self.source, lang));
            child.set_included_regions(regions);
        }
    }

    /// Visits `self` and all descendant trees in pre-order (parent before children).
    pub fn for_each_tree<F>(&self, visitor: &mut F)
    where
        F: FnMut(&LanguageTree),
    {
        visitor(self);
        for child in self.children.values() {
            child.for_each_tree(visitor);
        }
    }

    /// Returns the most specific language whose included regions contain
    /// `(start_row, start_col)..(end_row, end_col)`.
    pub fn language_for_range(
        &self,
        start_row: u32,
        start_col: u32,
        end_row: u32,
        end_col: u32,
    ) -> &str {
        for child in self.children.values() {
            let contains = child.included_regions.iter().any(|region| {
                region
                    .iter()
                    .any(|r| r.contains_points(start_row, start_col, end_row, end_col))
            });
            if contains {
                return child.language_for_range(start_row, start_col, end_row, end_col);
            }
        }
        &self.lang
    }

    /// Marks this tree invalid and bumps its revision. When `all` is true,
    /// recursively invalidates all child trees as well.
    pub fn invalidate(&mut self, all: bool) {
        self.valid_range = None;
        self.revision = self.revision.saturating_add(1);
        if all {
            for child in self.children.values_mut() {
                child.invalidate(true);
            }
        }
    }

    /// Returns the `NativeAttach` mask required by `LanguageTree` buffer listeners.
    pub(crate) const fn native_attach_spec() -> NativeAttach {
        NativeAttach {
            lines: false,
            bytes: true,
            changedtick: false,
            reload: true,
            detach: true,
            utf_sizes: false,
            preview: false,
        }
    }

    /// Handles a native buffer update event from `crate::script::native::BufUpdateEvent`.
    pub(crate) fn on_buf_update(&mut self, ev: &BufUpdateEvent) -> NativeResult {
        match *ev {
            BufUpdateEvent::Bytes {
                start_row,
                start_col,
                start_byte,
                old_end_row,
                old_end_col,
                old_end_byte,
                new_end_row,
                new_end_col,
                new_end_byte,
                ..
            } => {
                let edit = InputEdit {
                    start_byte: start_byte.max(0) as u32,
                    old_end_byte: old_end_byte.max(0) as u32,
                    new_end_byte: new_end_byte.max(0) as u32,
                    start_point: Point {
                        row: start_row.max(0) as u32,
                        col: start_col.max(0) as u32,
                    },
                    old_end_point: Point {
                        row: old_end_row.max(0) as u32,
                        col: old_end_col.max(0) as u32,
                    },
                    new_end_point: Point {
                        row: new_end_row.max(0) as u32,
                        col: new_end_col.max(0) as u32,
                    },
                };
                self.on_bytes(&edit);
                NativeResult::Keep
            }
            BufUpdateEvent::Reload { .. } => {
                self.invalidate(true);
                NativeResult::Keep
            }
            BufUpdateEvent::Detach { .. } => {
                self.destroy();
                NativeResult::Detach
            }
            BufUpdateEvent::Lines { .. } | BufUpdateEvent::ChangedTick { .. } => NativeResult::Keep,
        }
    }

    /// Destroys this tree and all child injection trees.
    pub fn destroy(&mut self) {
        for child in self.children.values_mut() {
            child.destroy();
        }
        self.children.clear();
        self.included_regions.clear();
        self.valid_range = None;
        self.destroyed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_injections_combined_separate_and_prune() {
        let mut root = LanguageTree::new(1, "markdown");
        root.apply_injections(&[
            InjectionSpec {
                lang: "lua".into(),
                range: ByteRange::new(2, 0, 20, 5, 0, 60),
                combined: false,
                include_children: false,
            },
            InjectionSpec {
                lang: "lua".into(),
                range: ByteRange::new(8, 0, 90, 10, 0, 120),
                combined: false,
                include_children: false,
            },
            InjectionSpec {
                lang: "markdown_inline".into(),
                range: ByteRange::new(0, 0, 0, 1, 10, 15),
                combined: true,
                include_children: false,
            },
            InjectionSpec {
                lang: "markdown_inline".into(),
                range: ByteRange::new(6, 0, 65, 7, 10, 80),
                combined: true,
                include_children: false,
            },
        ]);

        assert_eq!(root.children().len(), 2);
        assert_eq!(root.children()["lua"].included_regions().len(), 2);
        assert_eq!(
            root.children()["markdown_inline"].included_regions().len(),
            1
        );
        assert_eq!(
            root.children()["markdown_inline"].included_regions()[0].len(),
            2
        );

        assert_eq!(root.language_for_range(3, 0, 4, 0), "lua");
        assert_eq!(root.language_for_range(0, 2, 1, 5), "markdown_inline");
        assert_eq!(root.language_for_range(12, 0, 13, 0), "markdown");

        // Prune markdown_inline
        root.apply_injections(&[InjectionSpec {
            lang: "lua".into(),
            range: ByteRange::new(2, 0, 20, 5, 0, 60),
            combined: false,
            include_children: false,
        }]);
        assert_eq!(root.children().len(), 1);
        assert!(root.children().contains_key("lua"));
    }

    #[test]
    fn on_bytes_propagates_only_to_affected_children() {
        let mut root = LanguageTree::new(1, "markdown");
        root.apply_injections(&[
            InjectionSpec {
                lang: "c".into(),
                range: ByteRange::new(0, 0, 0, 2, 0, 30),
                combined: false,
                include_children: false,
            },
            InjectionSpec {
                lang: "rust".into(),
                range: ByteRange::new(10, 0, 100, 15, 0, 200),
                combined: false,
                include_children: false,
            },
        ]);
        root.set_valid_range(Some((0, 20)));
        root.children_mut()
            .get_mut("c")
            .unwrap()
            .set_valid_range(Some((0, 2)));
        root.children_mut()
            .get_mut("rust")
            .unwrap()
            .set_valid_range(Some((10, 15)));

        let c_rev_before = root.children()["c"].revision();
        let rust_rev_before = root.children()["rust"].revision();

        // Edit at byte 50..60 is after "c" (0..30) and before "rust" (100..200).
        root.on_bytes(&InputEdit {
            start_byte: 50,
            old_end_byte: 60,
            new_end_byte: 65,
            start_point: Point::new(5, 0),
            old_end_point: Point::new(6, 0),
            new_end_point: Point::new(6, 5),
        });

        assert!(!root.is_valid());
        assert!(root.children()["c"].is_valid());
        assert_eq!(root.children()["c"].revision(), c_rev_before);
        assert!(!root.children()["rust"].is_valid());
        assert_eq!(root.children()["rust"].revision(), rust_rev_before + 1);
    }

    #[test]
    fn for_each_tree_invalidate_and_destroy() {
        let mut root = LanguageTree::new(7, "html");
        root.apply_injections(&[
            InjectionSpec {
                lang: "css".into(),
                range: ByteRange::new(1, 0, 10, 3, 0, 40),
                combined: false,
                include_children: false,
            },
            InjectionSpec {
                lang: "javascript".into(),
                range: ByteRange::new(5, 0, 60, 8, 0, 90),
                combined: false,
                include_children: false,
            },
        ]);

        let mut visited = Vec::new();
        root.for_each_tree(&mut |t| visited.push(t.lang().to_string()));
        assert_eq!(visited, vec!["html", "css", "javascript"]);

        root.set_valid_range(Some((0, 10)));
        root.children_mut()
            .get_mut("css")
            .unwrap()
            .set_valid_range(Some((1, 3)));
        root.invalidate(false);
        assert!(!root.is_valid());
        assert!(root.children()["css"].is_valid());

        root.invalidate(true);
        assert!(!root.children()["css"].is_valid());

        root.destroy();
        assert!(root.is_destroyed());
        assert!(root.children().is_empty());
    }
}
