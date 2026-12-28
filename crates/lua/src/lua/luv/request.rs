//! The requests of libuv: who owns their memory, and when libuv may use it.
//!
//! A [`Request`] owns its storage and the memory that libuv uses besides it. [`Request::submit`]
//! lends it to one call ([`Ready`]). From then on it is in use, until libuv refuses the call or
//! gives the request to the callback ([`Done`]). A request that is dropped while it is in use
//! leaks what it owns. So no code outside of this file can free memory that libuv still uses, use
//! a request twice, or read a result that a worker thread still writes.

use super::native::{self, Loop, Text};
use super::{OwnedUvStorage, ReqKind, dns::UvGetNameInfo, posix as libc};
use crate::filesystem::Stat;
use crate::runtime_rs::uv::{
    luv_fs::kind,
    luv_req::UvGetAddrInfo,
    luv_stream::{self, Buffer},
};
use core::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_void},
    marker::PhantomData,
    mem,
    ptr::NonNull,
};

/// Ties the values of one submission together: no other submission has the same `'r`.
type Brand<'r> = PhantomData<Cell<&'r ()>>;

/// A request for the one call that it is made for.
#[repr(transparent)]
pub(super) struct Ready<'r>(NonNull<c_void>, Brand<'r>);

impl<'r> Ready<'r> {
    /// Give the request to no call, which has `status`.
    pub(super) fn refuse(self, status: i32) -> Submitted<'r> {
        Submitted(status.min(-1), PhantomData)
    }
}

/// The status of the call that got the request.
#[repr(transparent)]
pub(super) struct Submitted<'r>(i32, Brand<'r>);

impl Submitted<'_> {
    /// The status of a call that has none: its callback always comes.
    pub(super) fn accepted() -> Self {
        Self(0, PhantomData)
    }
}

/// The callback of a call that is done when it returns, if there is none.
#[repr(transparent)]
pub(super) struct Hook<'r, F>(Option<F>, Brand<'r>);

/// A request that libuv is done with. Only libuv makes one, for a callback.
#[repr(transparent)]
pub(super) struct Done<'r>(NonNull<c_void>, PhantomData<&'r c_void>);

impl Done<'_> {
    pub(super) fn address(&self) -> usize {
        self.0.addr().get()
    }
}

/// An initialized or zeroed request, for the calls that a request in use allows.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct Req<'r>(NonNull<c_void>, PhantomData<&'r c_void>);

impl Req<'_> {
    pub(super) fn as_ptr(self) -> *mut c_void {
        self.0.as_ptr()
    }
}

/// A filesystem request that libuv does not use.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct Fs<'r>(NonNull<c_void>, PhantomData<&'r c_void>);

/// The same, where nothing that was read from it is used any more.
#[repr(transparent)]
pub(super) struct FsMut<'r>(NonNull<c_void>, PhantomData<&'r mut c_void>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Idle,
    /// By libuv.
    Lent,
    /// By the one `FsResult`, or for good when its result was taken.
    Read,
}

/// The memory besides the request that libuv uses.
enum Kept {
    Nothing,
    Bytes(Vec<u8>),
    Directory(OpenDirectory),
}

#[repr(C, align(16))]
struct GetAddrInfoStorage {
    _prefix: [u8; mem::offset_of!(UvGetAddrInfo, addrinfo)],
    addrinfo: Cell<Option<OwnedAddrInfo>>,
    _tail: [u8; 384],
}

const _: () = assert!(
    mem::offset_of!(GetAddrInfoStorage, addrinfo) == mem::offset_of!(UvGetAddrInfo, addrinfo)
);
const _: () = assert!(size_of::<Option<OwnedAddrInfo>>() == size_of::<*mut libc::addrinfo>());

impl GetAddrInfoStorage {
    fn zeroed() -> Self {
        Self {
            _prefix: [0; mem::offset_of!(UvGetAddrInfo, addrinfo)],
            addrinfo: Cell::new(None),
            _tail: [0; 384],
        }
    }
}

#[repr(C, align(16))]
struct GetNameInfoStorage {
    _prefix: [u8; mem::offset_of!(UvGetNameInfo, host)],
    host: [u8; 1025],
    service: [u8; 32],
    _tail: [u8; 128],
}

const _: () =
    assert!(mem::offset_of!(GetNameInfoStorage, host) == mem::offset_of!(UvGetNameInfo, host));
const _: () = assert!(
    mem::offset_of!(GetNameInfoStorage, service) == mem::offset_of!(UvGetNameInfo, service)
);

impl GetNameInfoStorage {
    fn zeroed() -> Self {
        Self {
            _prefix: [0; mem::offset_of!(UvGetNameInfo, host)],
            host: [0; 1025],
            service: [0; 32],
            _tail: [0; 128],
        }
    }
}

enum RequestStorage {
    Opaque { _storage: OwnedUvStorage },
    GetAddrInfo(Vec<GetAddrInfoStorage>),
    GetNameInfo(Vec<GetNameInfoStorage>),
}

pub(super) struct Request {
    /// The start of `storage`.
    raw: NonNull<c_void>,
    storage: Option<RequestStorage>,
    kind: ReqKind,
    state: Cell<Use>,
    /// Whether libuv has its own copy of the path.
    owns_path: Cell<bool>,
    kept: RefCell<Kept>,
}

impl Drop for Request {
    fn drop(&mut self) {
        if self.state.get() == Use::Lent {
            mem::forget(self.storage.take());
            mem::forget(mem::replace(self.kept.get_mut(), Kept::Nothing));
        }
    }
}

impl Request {
    pub(super) fn new(kind: ReqKind) -> Self {
        let size = crate::ffi::libuv::uv_req_size(kind as i32);
        let (raw, storage) = match kind {
            ReqKind::GetAddrInfo => {
                assert!(size <= size_of::<GetAddrInfoStorage>());
                let mut buf = vec![GetAddrInfoStorage::zeroed()];
                let raw = NonNull::from(buf.as_mut_slice()).cast();
                (raw, RequestStorage::GetAddrInfo(buf))
            }
            ReqKind::GetNameInfo => {
                assert!(size <= size_of::<GetNameInfoStorage>());
                let mut buf = vec![GetNameInfoStorage::zeroed()];
                let raw = NonNull::from(buf.as_mut_slice()).cast();
                (raw, RequestStorage::GetNameInfo(buf))
            }
            _ => {
                let mut storage = OwnedUvStorage::new_zeroed(size);
                (
                    storage.as_non_null(),
                    RequestStorage::Opaque { _storage: storage },
                )
            }
        };
        Self {
            raw,
            storage: Some(storage),
            kind,
            state: Cell::new(Use::Idle),
            owns_path: Cell::new(false),
            kept: RefCell::new(Kept::Nothing),
        }
    }

    pub(super) fn native(&self) -> Req<'_> {
        Req(self.raw, PhantomData)
    }

    pub(super) fn is_fs(&self) -> bool {
        self.kind == ReqKind::Fs
    }

    /// libuv is done with this request, and says so with `done`.
    pub(super) fn finish(&self, done: &Done<'_>) {
        if done.0 == self.raw {
            self.state.set(Use::Idle);
        }
    }

    /// The status of `op`, which gives this request to a call with a callback.
    pub(super) fn submit(&self, op: impl for<'r> FnOnce(Ready<'r>) -> Submitted<'r>) -> i32 {
        self.lend(true, op)
    }

    /// The status of `op`, which gives this request to a call that is done when it returns, or to
    /// one that calls `callback`.
    pub(super) fn run<F>(
        &self,
        callback: Option<F>,
        op: impl for<'r> FnOnce(Ready<'r>, Hook<'r, F>) -> Submitted<'r>,
    ) -> i32 {
        let is_async = callback.is_some();
        self.owns_path.set(is_async);
        self.lend(is_async, |r| op(r, Hook(callback, PhantomData)))
    }

    fn lend(&self, is_async: bool, op: impl for<'r> FnOnce(Ready<'r>) -> Submitted<'r>) -> i32 {
        assert!(self.state.get() == Use::Idle, "a request is used once");
        self.state.set(Use::Lent);
        let Submitted(status, _) = op(Ready(self.raw, PhantomData));
        if status < 0 || !is_async {
            self.state.set(Use::Idle);
        }
        status
    }

    /// `uv_fs_read` of at most `bytes.len()` bytes into `bytes`, which [`FsResult::bytes`] shows.
    pub(super) fn read_file(
        &self,
        loop_: Loop,
        (fd, offset): (i32, i64),
        mut bytes: Vec<u8>,
        callback: Option<native::OnFs>,
    ) -> i32 {
        // The length argument to libuv's uv_buf_init is unsigned int on every target.
        let buffer = Buffer::new(bytes.as_mut_ptr(), bytes.len() as u32 as usize);
        self.kept.replace(Kept::Bytes(bytes));
        // SAFETY: `kept` holds the bytes until the request is not in use. libuv copies the buffer.
        self.run(callback, |r, hook| unsafe {
            native::uv_fs_read(loop_, r, fd, &buffer, 1, offset, hook)
        })
    }

    /// `uv_fs_readdir` of `dir`, which [`FsResult::cleanup`] gives back; `None` is an error.
    pub(super) fn read_directory(
        &self,
        loop_: Loop,
        dir: Option<OpenDirectory>,
        callback: Option<native::OnFs>,
    ) -> i32 {
        let raw = dir.as_ref().map(|dir| dir.raw);
        self.kept
            .replace(dir.map_or(Kept::Nothing, Kept::Directory));
        // SAFETY: `kept` holds the directory and its entries until the request is not in use.
        self.run(callback, |r, hook| unsafe {
            native::uv_fs_readdir(loop_, r, raw, hook)
        })
    }

    /// The addresses that `uv_getaddrinfo` found without a callback.
    pub(super) fn take_addresses(&self) -> Option<AddressList> {
        if self.kind != ReqKind::GetAddrInfo || self.state.get() != Use::Idle {
            return None;
        }
        self.state.set(Use::Read);
        let Some(RequestStorage::GetAddrInfo(buf)) = self.storage.as_ref() else {
            return None;
        };
        buf[0].addrinfo.take().map(AddressList::from_owned)
    }

    /// The host and service names that `uv_getnameinfo` found without a callback, once.
    pub(super) fn names(&self) -> Option<(&[u8], &[u8])> {
        let is_done = self.kind == ReqKind::GetNameInfo && self.state.get() == Use::Idle;
        if !is_done {
            return None;
        }
        self.state.set(Use::Read);
        let Some(RequestStorage::GetNameInfo(buf)) = self.storage.as_ref() else {
            return None;
        };
        Some((&buf[0].host, &buf[0].service))
    }
}

/// Linear token for a non-null `addrinfo` list owned by libuv; freed once via `uv_freeaddrinfo`.
#[repr(transparent)]
pub(super) struct OwnedAddrInfo(NonNull<libc::addrinfo>);

/// The addresses of a `getaddrinfo` call.
pub(super) struct AddressList(Option<OwnedAddrInfo>);

impl Drop for AddressList {
    fn drop(&mut self) {
        if let Some(list) = self.0.take() {
            native::uv_freeaddrinfo(list);
        }
    }
}

impl AddressList {
    pub(super) fn from_owned(list: OwnedAddrInfo) -> Self {
        Self(Some(list))
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &libc::addrinfo> {
        // SAFETY: the list is live and ends with a null pointer.
        let entry = |at: *mut libc::addrinfo| unsafe { at.as_ref() };
        let head = self
            .0
            .as_ref()
            .map_or(core::ptr::null_mut(), |list| list.0.as_ptr());
        core::iter::successors(entry(head), move |at| entry(at.ai_next))
    }
}

/// An entry of a directory. libuv owns the name.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Dirent<'n> {
    name: Option<Text<'n>>,
    pub(super) kind: i32,
}

impl<'n> Dirent<'n> {
    pub(super) fn name(&self) -> &'n [u8] {
        self.name.map_or(&[], Text::to_bytes)
    }
}

/// The start of `uv_dir_t`.
#[repr(C)]
struct DirectoryPrefix {
    entries: *mut Dirent<'static>,
    count: usize,
}

/// A directory of `uv_fs_opendir`.
pub(super) struct OpenDirectory {
    raw: NonNull<c_void>,
    /// Where libuv writes. A name in it lives until the cleanup of the request that read it, which
    /// clears it: only `FsResult::entries` shows them.
    entries: Vec<Dirent<'static>>,
}

/// A directory for `uv_fs_closedir`, which frees it.
#[repr(transparent)]
pub(super) struct ClosingDirectory(NonNull<c_void>);

impl OpenDirectory {
    pub(super) fn into_closing(self) -> ClosingDirectory {
        ClosingDirectory(self.raw)
    }

    /// Close the directory, whatever the status is.
    pub(super) fn close(self, loop_: Loop) {
        let request = Request::new(ReqKind::Fs);
        let dir = Some(self.into_closing());
        request.run(None, |r, hook| native::uv_fs_closedir(loop_, r, dir, hook));
        if let Some(result) = FsResult::open(&request) {
            result.cleanup();
        }
    }
}

/// The result of a filesystem request that libuv does not use. There is one at a time.
pub(super) struct FsResult<'q>(&'q Request);

impl Drop for FsResult<'_> {
    fn drop(&mut self) {
        self.0.state.set(Use::Idle);
    }
}

impl<'q> FsResult<'q> {
    pub(super) fn open(request: &'q Request) -> Option<Self> {
        if !request.is_fs() || request.state.get() != Use::Idle {
            return None;
        }
        request.state.set(Use::Read);
        Some(Self(request))
    }

    fn fs(&self) -> Fs<'_> {
        Fs(self.0.raw, PhantomData)
    }

    fn fs_mut(&mut self) -> FsMut<'_> {
        FsMut(self.0.raw, PhantomData)
    }

    pub(super) fn kind(&self) -> i32 {
        native::uv_fs_get_type(self.fs())
    }

    pub(super) fn result(&self) -> isize {
        native::uv_fs_get_result(self.fs())
    }

    pub(super) fn stat(&self) -> &Stat {
        native::uv_fs_get_statbuf(self.fs())
    }

    /// The path of the request, if libuv has a copy: mkdtemp and mkstemp write the new one there.
    /// Without a callback the others have the pointer of their caller, who may have freed it.
    pub(super) fn path(&self) -> Option<&[u8]> {
        let owned = self.0.owns_path.get() || matches!(self.kind(), kind::MKDTEMP | kind::MKSTEMP);
        let path = owned.then(|| native::uv_fs_get_path(self.fs()));
        path.flatten().map(Text::to_bytes)
    }

    /// The path that readlink or realpath found.
    pub(super) fn target(&self) -> &[u8] {
        let is_text = matches!(self.kind(), kind::READLINK | kind::REALPATH);
        match native::uv_fs_get_ptr(self.fs()).filter(|_| is_text) {
            // SAFETY: for these two it is text with a NUL, which lives until the cleanup.
            Some(text) => unsafe { CStr::from_ptr(text.as_ptr().cast()) }.to_bytes(),
            None => &[],
        }
    }

    /// The first eight fields of the `uv_statfs_t`.
    pub(super) fn statfs(&self) -> [u64; 8] {
        match native::uv_fs_get_ptr(self.fs()).filter(|_| self.kind() == kind::STATFS) {
            // SAFETY: the struct starts with eight uint64_t in the pinned libuv.
            Some(fields) => unsafe { fields.cast().read() },
            None => [0; 8],
        }
    }

    /// Show `f` the first `count` bytes that were read.
    pub(super) fn bytes<T>(&self, count: usize, f: impl FnOnce(&[u8]) -> T) -> T {
        match &*self.0.kept.borrow() {
            Kept::Bytes(bytes) => f(&bytes[..count.min(bytes.len())]),
            _ => f(&[]),
        }
    }

    /// Show `f` each entry that readdir read, with its index.
    pub(super) fn entries(&self, mut f: impl FnMut(usize, Dirent<'_>)) {
        if let Kept::Directory(dir) = &*self.0.kept.borrow() {
            let count = self.result().max(0) as usize;
            let entries = dir.entries.iter().take(count).enumerate();
            entries.for_each(|(index, &entry)| f(index, entry));
        }
    }

    /// The next entry of a scandir.
    pub(super) fn next_entry(&mut self) -> Result<Option<Dirent<'_>>, i32> {
        const END: i32 = luv_stream::EOF as i32;
        let mut entry = Dirent::default();
        match native::uv_fs_scandir_next(self.fs_mut(), &mut entry) {
            END => Ok(None),
            status @ ..0 => Err(status),
            _ => Ok(Some(entry)),
        }
    }

    /// Free what the request has, and take the directory of opendir, with room for `count` entries.
    pub(super) fn into_directory(self, count: usize) -> Option<OpenDirectory> {
        let is_open = self.kind() == kind::OPENDIR && self.result() >= 0;
        let raw = native::uv_fs_get_ptr(self.fs()).filter(|_| is_open)?;
        // This makes the pointer null: nobody takes the directory again.
        self.cleanup();
        let mut entries = vec![Dirent::default(); count];
        let prefix = DirectoryPrefix {
            entries: entries.as_mut_ptr(),
            count,
        };
        // SAFETY: a new uv_dir_t, whose first two fields the user of libuv sets.
        unsafe { raw.cast().write(prefix) };
        Some(OpenDirectory { raw, entries })
    }

    /// Free what the request has. The directory that it read is the caller's again.
    pub(super) fn cleanup(mut self) -> Option<OpenDirectory> {
        native::uv_fs_req_cleanup(self.fs_mut());
        match self.0.kept.replace(Kept::Nothing) {
            Kept::Directory(dir) => Some(dir),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_lent_once_and_free_after_a_refusal() {
        let request = Request::new(ReqKind::Fs);
        assert!(request.state.get() == Use::Idle);
        assert_eq!(request.submit(|r| r.refuse(-5)), -5);
        assert!(request.state.get() == Use::Idle);
        assert_eq!(request.submit(|_| Submitted::accepted()), 0);
        assert!(request.state.get() == Use::Lent);
        assert!(FsResult::open(&request).is_none());
    }

    #[test]
    fn there_is_one_result_at_a_time() {
        let request = Request::new(ReqKind::Fs);
        let first = FsResult::open(&request);
        assert!(first.is_some() && FsResult::open(&request).is_none());
        drop(first);
        assert!(FsResult::open(&request).is_some());
        assert!(FsResult::open(&Request::new(ReqKind::Write)).is_none());
    }
}
