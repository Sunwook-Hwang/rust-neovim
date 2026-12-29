//! A Blob, the bytes that a script value refers to, and what the builtins do with one.
use super::arg_check::ArgType;
use super::kept::Kept;
use super::shared::OwnedBlob;
use super::{BLOB, EvalArgs, Value, ValueMut, ValueView, refusal};
use crate::message::{FormatArg, emsg_cstr, semsg_fmt};
use core::cell::{Cell, Ref, RefMut};
use core::ffi::CStr;
use core::ptr;
use std::rc::Rc;

/// The bytes lie behind a cell. See [`Kept`] for the ways to read them.
#[derive(Default)]
pub struct Blob {
    bytes: Kept<Vec<u8>>,
    pub lock: Cell<i32>,
}

impl Blob {
    /// The number of bytes.
    #[inline]
    pub fn len(&self) -> i32 {
        self.look().len() as i32
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.look().is_empty()
    }

    /// The bytes for a short look: see [`Kept::look`].
    #[inline]
    pub(in crate::value) fn look(&self) -> Ref<'_, Vec<u8>> {
        self.bytes.look()
    }

    /// The bytes as they are now: see [`Kept::read`].
    #[inline]
    pub fn read(&self) -> Rc<Vec<u8>> {
        self.bytes.read()
    }

    /// The bytes for a change: see [`Kept::change`].
    #[inline]
    pub(in crate::value) fn change(&self) -> RefMut<'_, Vec<u8>> {
        self.bytes.change()
    }

    #[inline]
    pub fn byte(&self, at: usize) -> Option<u8> {
        self.look().get(at).copied()
    }

    /// Puts `byte` in the place of the one at `at`, if there is one.
    pub fn set_byte(&self, at: usize, byte: u8) {
        if let Some(own) = self.change().get_mut(at) {
            *own = byte;
        }
    }

    pub fn push(&self, byte: u8) {
        self.change().push(byte);
    }

    /// Adds `bytes`, which are none of this Blob, behind the last one.
    pub fn extend(&self, bytes: &[u8]) {
        self.change().extend_from_slice(bytes);
    }

    /// Puts `byte` before the one at `at`, or behind the last one when `at` is the length.
    pub fn insert(&self, at: usize, byte: u8) {
        self.change().insert(at, byte);
    }

    /// Takes out the byte at `at`, if there is one.
    pub fn remove(&self, at: usize) {
        let mut bytes = self.change();
        if at < bytes.len() {
            bytes.remove(at);
        }
    }

    pub fn reverse(&self) {
        self.change().reverse();
    }

    fn make(bytes: Vec<u8>) -> OwnedBlob {
        let bytes = Kept::new(bytes);
        OwnedBlob::of(Self {
            bytes,
            lock: Cell::new(0),
        })
    }

    /// Sets the byte at `at`, or adds it when `at` is the end.
    pub fn set_or_append(&self, at: usize, byte: u8) {
        let mut bytes = self.change();
        if at == bytes.len() {
            bytes.push(byte);
        } else if let Some(place) = bytes.get_mut(at) {
            *place = byte;
        }
    }
}

impl Value {
    /// The Blob of this value; `None` for other kinds and for a null one.
    #[inline]
    pub fn as_blob(&self) -> Option<&OwnedBlob> {
        match self.view() {
            ValueView::Blob(blob) => blob,
            _ => None,
        }
    }

    /// The bytes of the Blob of this value as they are now, none for a null one and for other kinds.
    #[inline]
    pub fn blob_bytes(&self) -> Rc<Vec<u8>> {
        self.as_blob().map_or_else(Rc::default, |blob| blob.read())
    }

    /// Makes this value refer to a new Blob with `bytes`. The lock of the value stays.
    #[inline]
    pub fn set_blob_bytes(&mut self, bytes: Vec<u8>) {
        self.put(Blob::make(bytes).into());
    }

    /// Replaces the Blob by its byte at `at`. `false` with an error when there is none.
    pub fn index_blob(&mut self, at: i64) -> bool {
        match resolve_blob_index(self.as_blob().map_or(0, |blob| blob.len()), at) {
            Ok(at) => {
                let byte = self.as_blob().and_then(|blob| blob.look().get(at).copied());
                let byte = byte.unwrap_or_default();
                self.clear();
                self.set_number(byte.into());
                true
            }
            Err(at) => {
                report_blob_index_error(at);
                false
            }
        }
    }

    /// Replaces the Blob by its bytes from `first` to `last`, without the last one when `exclusive`.
    pub fn slice_blob(&mut self, first: i64, last: i64, exclusive: bool) {
        let bytes = self.blob_bytes();
        let part = resolve_blob_slice_range(bytes.len() as i32, first, last, exclusive)
            .map(|(start, count)| bytes[start..start + count].to_vec());
        self.clear();
        match part {
            Some(part) => self.set_blob_bytes(part),
            None => self.put(Self::empty(BLOB)),
        }
    }

    /// Makes this value a Blob with the bytes of `from`, not locked. A null Blob gives a null one.
    pub fn copy_blob_from(&mut self, from: Option<&OwnedBlob>) {
        self.set_lock(0);
        match from {
            Some(from) => self.set_blob_bytes(from.look().clone()),
            None => self.put(Self::empty(BLOB)),
        }
    }
}

/// Whether two Blobs have the same bytes. A null Blob is an empty one.
pub fn blob_equal(a: Option<&OwnedBlob>, b: Option<&OwnedBlob>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.same(b) || *a.look() == *b.look(),
        (a, b) => a.or(b).is_none_or(|blob| blob.is_empty()),
    }
}

/// Normalization of a Vimscript blob slice `[n1..=n2]` (or `[n1..n2)` when
/// `exclusive` is true). Returns `Some((start, count))` for non-empty slices, or `None` when empty.
#[inline]
pub fn resolve_blob_slice_range(
    len: i32,
    n1_arg: i64,
    n2_arg: i64,
    exclusive: bool,
) -> Option<(usize, usize)> {
    let len = i64::from(len);
    let mut n1 = n1_arg;
    let mut n2 = n2_arg;
    if n1 < 0 {
        n1 = len.wrapping_add(n1);
        if n1 < 0 {
            n1 = 0;
        }
    }
    if n2 < 0 {
        n2 = len.wrapping_add(n2);
    } else if n2 >= len {
        n2 = len - i64::from(!exclusive);
    }
    if exclusive {
        n2 = n2.wrapping_sub(1);
    }
    if n1 >= len || n2 < 0 || n1 > n2 {
        None
    } else {
        Some((n1 as usize, (n2 - n1 + 1) as usize))
    }
}

/// Normalization of a Vimscript blob index.
/// Returns `Ok(index)` when in bounds, or `Err(normalized_index)` for error reporting.
#[inline]
pub fn resolve_blob_index(len: i32, idx_arg: i64) -> Result<usize, i64> {
    let mut idx = idx_arg;
    if idx < 0 {
        idx = i64::from(len).wrapping_add(idx);
    }
    if idx >= 0 && idx < i64::from(len) {
        Ok(idx as usize)
    } else {
        Err(idx)
    }
}

/// Whether a byte can be set or added at `idx` (`0 <= idx <= len`).
#[inline]
pub fn validate_blob_index(len: i32, idx: i64) -> bool {
    idx >= 0 && idx <= i64::from(len)
}

/// Whether `n2` can end a range from `n1` (`0 <= n2 < len && n2 >= n1`).
#[inline]
pub fn validate_blob_range(len: i32, n1: i64, n2: i64) -> bool {
    n2 >= 0 && n2 < i64::from(len) && n2 >= n1
}

/// Normalizes the inclusive end of `remove(blob, idx, end)` once `idx` (already
/// resolved) is in range: `Err(bad_end)` when it is out of range or before `idx`.
#[inline]
pub fn resolve_blob_remove_end(len: i32, idx: usize, end_arg: i64) -> Result<usize, i64> {
    let end = if end_arg < 0 {
        i64::from(len).wrapping_add(end_arg)
    } else {
        end_arg
    };
    if end >= i64::from(len) || (idx as i64) > end {
        Err(end)
    } else {
        Ok(end as usize)
    }
}

fn report_blob_index_error(at: i64) {
    semsg_fmt(
        c"E979: Blob index out of range: %lld",
        &[FormatArg::Signed(at)],
    );
}

/// Sets the bytes of `dest` from `first` to `last` to those of the Blob `source`. A caller checked the
/// range; `false` with an error when the lengths differ.
pub fn blob_set_range(dest: &Blob, first: i64, last: i64, source: &Value) -> bool {
    // A Blob that is assigned to itself does not change.
    let same = source
        .as_blob()
        .is_none_or(|source| ptr::eq(dest, &**source));
    let source = source
        .as_blob()
        .filter(|_| !same)
        .map(|source| source.read());
    let source = source.as_ref().map_or(&[][..], |source| source.as_slice());
    let count = if same {
        dest.len() as usize
    } else {
        source.len()
    };
    if last.wrapping_sub(first).wrapping_add(1) != count as i64 {
        emsg_cstr(c"E972: Blob value does not have the right number of bytes");
        return false;
    }
    if !source.is_empty() {
        let first = first as usize;
        dest.change()[first..first + count].copy_from_slice(source);
    }
    true
}

/// `remove({blob}, {idx} [, {end}])`: takes one byte out as a Number, or a part as a Blob.
pub fn blob_remove(args: &mut [Value], ret: &mut Value, name: &CStr) {
    let [first, rest @ ..] = args else { return };
    if first
        .as_blob()
        .is_some_and(|blob| refusal::refuse_locked(blob.lock.get(), name.to_bytes()))
    {
        return;
    }
    let number = |at: usize| {
        let mut failed = false;
        let number = rest.get(at)?.get_number(Some(&mut failed));
        (!failed).then_some(number)
    };
    let len = first.as_blob().map_or(0, |blob| blob.len());
    let Some(at) = number(0) else { return };
    let at = match resolve_blob_index(len, at) {
        Ok(at) => at,
        Err(at) => return report_blob_index_error(at),
    };
    // The end is evaluated only once the start is in range.
    let end = if rest.get(1).is_some_and(|end| end.kind() != super::UNKNOWN) {
        let Some(end) = number(1) else { return };
        match resolve_blob_remove_end(len, at, end) {
            Ok(end) => Some(end),
            Err(end) => return report_blob_index_error(end),
        }
    } else {
        None
    };
    let Some(blob) = first.as_blob() else {
        return;
    };
    match end {
        None => ret.set_number(blob.change().remove(at).into()),
        Some(end) => ret.set_blob_bytes(blob.change().drain(at..=end).collect()),
    }
}

/// `blob2list({blob})`. An argument of another type gives an error and an empty List.
pub fn f_blob2list(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let Some(list) = ret.alloc_list(-3) else {
        return;
    };
    let Some(blob) = args.get(0).filter(|blob| ArgType::Blob.check(blob.0, 0)) else {
        return;
    };
    if let Some(blob) = blob.0.as_blob() {
        list.items
            .change()
            .extend(blob.look().iter().map(|&byte| Value::number(byte.into())));
    }
}

/// `list2blob({list})`. A value that is no byte gives an error and an empty Blob.
pub fn f_list2blob(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.0.set_blob_bytes(Vec::new());
    let Some(list) = args.get(0).filter(|list| ArgType::List.check(list.0, 0)) else {
        return;
    };
    let Some(list) = list.as_list() else { return };
    let mut bytes = Vec::with_capacity(list.len() as usize);
    // A value of a wrong kind shows a message, which can run script code.
    for value in list.read().iter() {
        let mut failed = false;
        let number = value.get_number(Some(&mut failed));
        if failed {
            return;
        }
        let Ok(byte) = u8::try_from(number) else {
            // Neovim's formatter does not know `%llX`, so its message has no number.
            emsg_cstr(reovim_base::errors::E_INVALID_VALUE_FOR_BLOB_NR);
            return;
        };
        bytes.push(byte);
    }
    ret.0.clear();
    ret.0.set_blob_bytes(bytes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_index_and_slice_range_helpers_match_vim_semantics() {
        assert_eq!(resolve_blob_slice_range(5, 1, 3, false), Some((1, 3)));
        assert_eq!(resolve_blob_slice_range(5, 1, 3, true), Some((1, 2)));
        assert_eq!(resolve_blob_slice_range(5, -2, -1, false), Some((3, 2)));
        assert_eq!(resolve_blob_slice_range(5, -10, 10, false), Some((0, 5)));
        assert_eq!(resolve_blob_slice_range(5, 4, 2, false), None);
        assert_eq!(resolve_blob_slice_range(0, 0, 0, false), None);

        assert_eq!(resolve_blob_index(5, 0), Ok(0));
        assert_eq!(resolve_blob_index(5, -1), Ok(4));
        assert_eq!(resolve_blob_index(5, 5), Err(5));
        assert_eq!(resolve_blob_index(5, -6), Err(-1));

        assert!(validate_blob_index(5, 0));
        assert!(validate_blob_index(5, 5));
        assert!(!validate_blob_index(5, -1));
        assert!(!validate_blob_index(5, 6));

        assert!(validate_blob_range(5, 1, 4));
        assert!(!validate_blob_range(5, 3, 2));
        assert!(!validate_blob_range(5, 0, 5));
    }
}
