//! Whether two values are equal, as `==` on lists and dictionaries and `assert_equal()` see it.
use super::shared::OwnedPartial;
use super::{Dict, FUNC, List, PARTIAL, Value, ValueView, blob_equal};
use core::ffi::CStr;
use core::ptr;
use core::sync::atomic::{AtomicI32, Ordering};

/// How deep the comparison under way is inside containers.
static DEPTH: AtomicI32 = AtomicI32::new(0);
/// How deep it may go. Each value found below that is taken as equal and lowers it by one, so that
/// two containers that hold themselves are compared in a reasonable time.
static LIMIT: AtomicI32 = AtomicI32::new(0);

/// One more level of containers, until this is dropped.
struct Level;

impl Level {
    #[inline]
    fn enter() -> Self {
        if DEPTH.load(Ordering::Relaxed) == 0 {
            LIMIT.store(1000, Ordering::Relaxed);
        }
        DEPTH.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for Level {
    #[inline]
    fn drop(&mut self) {
        DEPTH.fetch_sub(1, Ordering::Relaxed);
    }
}

fn is_same<T>(a: Option<&T>, b: Option<&T>) -> bool {
    a.map(ptr::from_ref) == b.map(ptr::from_ref)
}

/// Whether two texts are the same up to their first NUL.
#[inline]
fn text_equal(a: &CStr, b: &CStr, ic: bool) -> bool {
    if ic {
        crate::text_unicode::utf_casecmp(a.to_bytes(), b.to_bytes()) == 0
    } else {
        a == b
    }
}

/// Whether the lists have equal values. No list equals an empty one.
pub fn list_equal(a: Option<&List>, b: Option<&List>, ic: bool) -> bool {
    if is_same(a, b) {
        return true;
    }
    let len = |list: Option<&List>| list.map_or(0, List::len);
    if len(a) != len(b) {
        return false;
    }
    let (Some(a), Some(b)) = (a, b) else {
        return true;
    };
    let (a, b) = (a.look(), b.look());
    a.iter().zip(&*b).all(|(a, b)| a.equals(b, ic))
}

/// Whether the dictionaries have the same names with equal values. No dictionary equals an empty one.
pub fn dict_equal(a: Option<&Dict>, b: Option<&Dict>, ic: bool) -> bool {
    if is_same(a, b) {
        return true;
    }
    let len = |dict: Option<&Dict>| dict.map_or(0, Dict::len);
    if len(a) != len(b) {
        return false;
    }
    let (Some(a), Some(b)) = (a, b) else {
        return true;
    };
    let (a, b) = (a.look(), b.look());
    a.items().all(|(item, hash)| {
        b.find_hashed(item.name().to_bytes(), hash)
            .is_some_and(|other| item.value.equals(&other.value, ic))
    })
}

/// Whether two Funcrefs, of which none is a null Partial, call the same: function, dictionary and
/// arguments.
pub fn functions_equal(a: &Value, b: &Value, ic: bool) -> bool {
    // No name and an empty one are the same.
    fn name(value: &Value) -> &[u8] {
        let partial = value.as_partial().map(|partial| partial.name());
        partial.or(value.as_text()).unwrap_or_default().to_bytes()
    }
    if name(a) != name(b) {
        return false;
    }
    let (a, b) = (a.as_partial(), b.as_partial());
    fn self_of(partial: Option<&OwnedPartial>) -> Option<&Dict> {
        partial?.dict.as_deref()
    }
    let (self_a, self_b) = (self_of(a), self_of(b));
    // Here an empty dictionary is another one than none.
    if self_a.is_some() != self_b.is_some() || !dict_equal(self_a, self_b, ic) {
        return false;
    }
    let args_a = a.map_or(&[][..], |partial| &partial.args);
    let args_b = b.map_or(&[][..], |partial| &partial.args);
    args_a.len() == args_b.len() && args_a.iter().zip(args_b).all(|(a, b)| a.equals(b, ic))
}

impl Value {
    /// `tv_equal()`: whether the values are of one kind and equal; `ic` ignores case in texts.
    pub fn equals(&self, other: &Self, ic: bool) -> bool {
        let callable = |value: &Self| matches!(value.kind(), FUNC | PARTIAL);
        if self.kind() != other.kind() && !(callable(self) && callable(other)) {
            return false;
        }
        let depth = DEPTH.load(Ordering::Relaxed);
        if depth == 0 {
            // The limit is for what lies inside a container; a search of a list compares these most.
            if let (Some(a), Some(b)) = (self.as_number(), other.as_number()) {
                return a == b;
            }
        } else if depth >= LIMIT.load(Ordering::Relaxed) {
            LIMIT.fetch_sub(1, Ordering::Relaxed);
            return true;
        }
        match (self.view(), other.view()) {
            (ValueView::List(_), _) => {
                let _level = Level::enter();
                list_equal(
                    self.as_list().map(|list| &**list),
                    other.as_list().map(|list| &**list),
                    ic,
                )
            }
            (ValueView::Dict(_), _) => {
                let _level = Level::enter();
                dict_equal(
                    self.as_dict().map(|dict| &**dict),
                    other.as_dict().map(|dict| &**dict),
                    ic,
                )
            }
            (ValueView::Partial(None), _) | (_, ValueView::Partial(None)) => false,
            (ValueView::Partial(_) | ValueView::Func(_), _) => {
                let _level = Level::enter();
                functions_equal(self, other, ic)
            }
            (ValueView::Blob(_), _) => blob_equal(self.as_blob(), other.as_blob()),
            (ValueView::Number(a), ValueView::Number(b)) => a == b,
            (ValueView::Float(a), ValueView::Float(b)) => a == b,
            (ValueView::Text(_), _) => {
                let (a, b) = (self.as_text(), other.as_text());
                text_equal(a.unwrap_or_default(), b.unwrap_or_default(), ic)
            }
            (ValueView::Bool(a), ValueView::Bool(b))
            | (ValueView::Special(a), ValueView::Special(b)) => a == b,
            _ => false,
        }
    }
}
