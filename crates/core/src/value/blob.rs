//! A Blob, the bytes that a script value refers to, and what the builtins do with one.
use super::arg_check::ArgType;
use super::owned::{Container, Counted, OwnedBlob};
use super::{EvalArgs, TypedPayload, Value, ValueMut, refusal};
use crate::message::{FormatArg, emsg_cstr, semsg_fmt};
use core::cell::Cell;
use core::ffi::CStr;
use core::ptr;

#[derive(Default)]
pub struct Blob {
    pub bytes: Vec<u8>,
    pub refs: i32,
    pub lock: i32,
}

impl Blob {
    /// The number of bytes.
    #[inline]
    pub const fn len(&self) -> i32 {
        self.bytes.len() as i32
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Makes an empty Blob that nothing refers to yet.
    #[inline]
    fn alloc_new() -> &'static mut Self {
        Box::leak(Box::default())
    }

    /// Sets the byte at `at`, or adds it when `at` is the end.
    pub fn set_or_append(&mut self, at: usize, byte: u8) {
        if at == self.bytes.len() {
            self.bytes.push(byte);
        } else if let Some(place) = self.bytes.get_mut(at) {
            *place = byte;
        }
    }
}

impl Counted for Blob {
    #[inline]
    fn count(&mut self) -> &Cell<i32> {
        Cell::from_mut(&mut self.refs)
    }

    fn dispose(&'static mut self) {
        // SAFETY: every Blob comes from the `Box` of `alloc_new`, and nothing refers to it any more.
        drop(unsafe { Box::from_raw(self) });
    }
}

impl Container for Blob {
    #[inline]
    fn payload(container: *mut Self) -> TypedPayload {
        TypedPayload::Blob(container)
    }
}

impl Value {
    /// The Blob of this value; `None` for other kinds and for a null one.
    #[inline]
    pub fn as_blob(&self) -> Option<&Blob> {
        // SAFETY: a Blob that is not null lives as long as the value that refers to it.
        unsafe { self.blob_ptr().as_ref() }
    }

    /// As [`Self::as_blob`], to change the Blob.
    #[inline]
    pub fn as_blob_mut(&mut self) -> Option<&mut Blob> {
        // SAFETY: as `as_blob`. No reference to a Blob lives while script code runs.
        unsafe { self.blob_ptr().as_mut() }
    }

    /// The bytes of the Blob of this value, none for a null one and for other kinds.
    #[inline]
    pub fn blob_bytes(&self) -> &[u8] {
        self.as_blob().map_or(&[], |blob| &blob.bytes)
    }

    /// Makes this value refer to a new, empty Blob. The lock of the value stays.
    #[inline]
    pub fn alloc_blob(&mut self) -> &mut Blob {
        let blob = Blob::alloc_new();
        self.set_payload(TypedPayload::Blob(OwnedBlob::share(blob).into_raw()));
        blob
    }

    /// Makes this value refer to a new Blob with `bytes`. The lock of the value stays.
    #[inline]
    pub fn set_blob_bytes(&mut self, bytes: Vec<u8>) {
        self.alloc_blob().bytes = bytes;
    }

    /// Replaces the Blob by its byte at `at`. `false` with an error when there is none.
    pub fn index_blob(&mut self, at: i64) -> bool {
        let bytes = self.blob_bytes();
        match resolve_blob_index(bytes.len() as i32, at) {
            Ok(at) => {
                let byte = bytes[at];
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
            None => self.set_payload(TypedPayload::Blob(ptr::null_mut())),
        }
    }

    /// Makes this value a Blob with the bytes of `from`, not locked. A null Blob gives a null one.
    pub fn copy_blob_from(&mut self, from: Option<&Blob>) {
        self.lock = 0;
        match from {
            Some(from) => self.set_blob_bytes(from.bytes.clone()),
            None => self.set_payload(TypedPayload::Blob(ptr::null_mut())),
        }
    }
}

/// Whether two Blobs have the same bytes. A null Blob is an empty one.
pub fn blob_equal(a: Option<&Blob>, b: Option<&Blob>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => ptr::eq(a, b) || a.bytes == b.bytes,
        (a, b) => a.or(b).is_none_or(Blob::is_empty),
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
pub fn blob_set_range(dest: &mut Blob, first: i64, last: i64, source: &Value) -> bool {
    // A Blob that is assigned to itself does not change.
    let same = ptr::eq(dest, source.blob_ptr());
    let source = if same { &[] } else { source.blob_bytes() };
    let count = if same { dest.bytes.len() } else { source.len() };
    if last.wrapping_sub(first).wrapping_add(1) != count as i64 {
        emsg_cstr(c"E972: Blob value does not have the right number of bytes");
        return false;
    }
    if !source.is_empty() {
        let first = first as usize;
        dest.bytes[first..first + count].copy_from_slice(source);
    }
    true
}

/// `remove({blob}, {idx} [, {end}])`: takes one byte out as a Number, or a part as a Blob.
pub fn blob_remove(args: &mut [Value], ret: &mut Value, name: &CStr) {
    let [first, rest @ ..] = args else { return };
    if first
        .as_blob()
        .is_some_and(|blob| refusal::refuse_locked(blob.lock, name.to_bytes()))
    {
        return;
    }
    let number = |at: usize| {
        let mut failed = false;
        let number = rest.get(at)?.get_number(Some(&mut failed));
        (!failed).then_some(number)
    };
    let len = first.as_blob().map_or(0, Blob::len);
    let Some(at) = number(0) else { return };
    let at = match resolve_blob_index(len, at) {
        Ok(at) => at,
        Err(at) => return report_blob_index_error(at),
    };
    // The end is evaluated only once the start is in range.
    let end = if rest.get(1).is_some_and(|end| end.kind != super::UNKNOWN) {
        let Some(end) = number(1) else { return };
        match resolve_blob_remove_end(len, at, end) {
            Ok(end) => Some(end),
            Err(end) => return report_blob_index_error(end),
        }
    } else {
        None
    };
    let Some(blob) = first.as_blob_mut() else {
        return;
    };
    match end {
        None => ret.set_number(blob.bytes.remove(at).into()),
        Some(end) => ret.set_blob_bytes(blob.bytes.drain(at..=end).collect()),
    }
}

/// `blob2list({blob})`. An argument of another type gives an error and an empty List.
pub fn f_blob2list(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let Some(mut list) = ret.alloc_list(-3) else {
        return;
    };
    let Some(blob) = args.get(0).filter(|blob| ArgType::Blob.check(blob.0, 0)) else {
        return;
    };
    for &byte in blob.0.blob_bytes() {
        list.append_number(byte.into());
    }
}

/// `list2blob({list})`. A value that is no byte gives an error and an empty Blob.
pub fn f_list2blob(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let blob = ret.0.alloc_blob();
    let Some(list) = args.get(0).filter(|list| ArgType::List.check(list.0, 0)) else {
        return;
    };
    let Some(list) = list.as_list() else { return };
    let mut bytes = Vec::with_capacity(list.len() as usize);
    for value in list.iter() {
        let mut failed = false;
        let number = value.get_number(Some(&mut failed));
        if failed {
            return;
        }
        let Ok(byte) = u8::try_from(number) else {
            semsg_fmt(
                c"E1239: Invalid value for blob: 0x%llX",
                &[FormatArg::Signed((number as i32).into())],
            );
            return;
        };
        bytes.push(byte);
    }
    blob.bytes = bytes;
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
