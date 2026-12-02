use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{CStr, CString, OsStr};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::SystemTime;

use steel::SteelVal;
use steel::parser::parser::StartupRequire;
use steel::steel_vm::VmCore;
use steel::steel_vm::engine::{
    CachedSourcedFile, DeferredHashMap, DependencyFile, PendingColdLoader, RelocatableModuleCold,
    RelocatableModuleHot, RelocatableModuleImage, SpanTable, StartupColdImage, StartupHotImage,
    StartupProgram, StartupProgramImage, StartupSourcedFile, TopLevelUnit, dependency_files_match,
    load_span_chunk, split_top_level_forms,
};
use steel::steel_vm::portable::{
    adopt_image_root, portable_path, portable_root, portable_startup_image_split, rebase,
};
use xxhash_rust::xxh3::xxh3_128;

use super::cache_gc;
use super::{SteelErr, runtime};

const MAGIC: &[u8] = b"RVISCMC";
// MAGIC (7) + key (16) + hot_len (8) + hot_xxh3 (16) + cold_xxh3 (16) + table_len (8)
// + table_xxh3 (16) + spans_len (8) + spans_xxh3 (16) = 111 bytes. The table (see
// `encode_table`), then hot, then cold follow. The hot section ends with its span table
// (spans_len bytes); hot_xxh3 covers the hot bytes before it, so a warm launch never reads
// the spans.
const HEADER_LEN: u64 = 7 + 16 + 8 + 16 + 16 + 8 + 16 + 8 + 16;
const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
const MOD_MAGIC: &[u8] = b"RVIMOD4";
// The first 87 bytes of the `HEADER_LEN` layout (no span fields); the table holds only the root.
const MOD_HEADER_LEN: usize = 7 + 16 + 8 + 16 + 16 + 8 + 16;
const MAX_MOD_BYTES: u64 = 16 * 1024 * 1024;
const SOURCED_MAGIC: &[u8] = b"RVISRC1";
// SOURCED_MAGIC (7) + init_key (16) + content_hash (16) + base_sym (8) + base_const (8) + payload_xxh3 (16) = 71 bytes.
const SOURCED_HEADER_LEN: usize = 7 + 16 + 16 + 8 + 8 + 16;
const MAX_SOURCED_BYTES: u64 = 4 * 1024 * 1024;
/// Content-derived id of the Steel compiler, image formats and engine bindings (`build.rs`).
/// It keys every image in place of the binary, so an update that leaves them alone keeps hits.
const CACHE_ABI: &str = env!("REOVIM_STEEL_CACHE_ABI");

type RecordedSourced = (Vec<StartupSourcedFile>, Vec<StartupRequire>);

thread_local! {
    static CONFIG_STARTUP: Cell<bool> = const { Cell::new(false) };
    static ACTIVE_INIT_KEY: Cell<Option<[u8; 16]>> = const { Cell::new(None) };
    static STARTUP_SOURCED_RECORD: RefCell<Option<RecordedSourced>> = const { RefCell::new(None) };
    static STARTUP_SOURCED_REPLAY: RefCell<Vec<StartupSourcedFile>> = const { RefCell::new(Vec::new()) };
    static PENDING_IMAGE_WRITE: RefCell<Option<PendingImageWrite>> = const { RefCell::new(None) };
}

/// The background `init.image` write: running on its thread, or (on one or two CPUs) waiting
/// for the main loop's first idle turn, after the first screen, so it never competes with it.
enum PendingImageWrite {
    Running(std::thread::JoinHandle<()>),
    Queued(Box<dyn FnOnce() + Send>),
}

/// Threads this module started; reported in the cold stats.
static THREADS_STARTED: AtomicUsize = AtomicUsize::new(0);

fn sourced_cache_path(path: &Path) -> Option<PathBuf> {
    let dir = steel_cache_dir()?.join("sourced");
    let path_hash = xxh3_128(path.as_os_str().as_encoded_bytes());
    Some(dir.join(format!("{path_hash:032x}.img")))
}

/// Load a persisted post-startup sourced file image (`RVISRC1`) when `init_key`,
/// `content_hash`, `base_sym_count`, `base_const_count`, and payload `xxh3` all match.
pub(super) fn read_sourced_disk_cache(
    path: &Path,
    content_hash: [u8; 16],
    base_sym_count: usize,
    base_const_count: usize,
) -> Option<CachedSourcedFile> {
    let init_key = ACTIVE_INIT_KEY.get()?;
    let cache_file = sourced_cache_path(path)?;
    let bytes = std::fs::read(&cache_file).ok()?;
    if bytes.len() < SOURCED_HEADER_LEN || bytes.len() as u64 > MAX_SOURCED_BYTES {
        return None;
    }
    if &bytes[..7] != SOURCED_MAGIC
        || bytes[7..23] != init_key
        || bytes[23..39] != content_hash
        || u64::from_le_bytes(bytes[39..47].try_into().ok()?) != base_sym_count as u64
        || u64::from_le_bytes(bytes[47..55].try_into().ok()?) != base_const_count as u64
    {
        return None;
    }
    let payload = &bytes[SOURCED_HEADER_LEN..];
    if xxh3_128(payload).to_le_bytes() != bytes[55..71] {
        return None;
    }
    CachedSourcedFile::from_bytes(payload).ok()
}

/// Persist a compiled post-startup sourced file (`RVISRC1`) atomically to disk.
#[cold]
pub(super) fn write_sourced_disk_cache(
    path: &Path,
    content_hash: [u8; 16],
    base_sym_count: usize,
    base_const_count: usize,
    entry: &CachedSourcedFile,
) {
    let Some(init_key) = ACTIVE_INIT_KEY.get().filter(|_| cache_writable()) else {
        return;
    };
    let Some(cache_file) = sourced_cache_path(path) else {
        return;
    };
    let Ok(payload) = entry.to_bytes() else {
        return;
    };
    let _ = write_atomic(&cache_file, &mut |file| {
        file.write_all(SOURCED_MAGIC)?;
        file.write_all(&init_key)?;
        file.write_all(&content_hash)?;
        file.write_all(&(base_sym_count as u64).to_le_bytes())?;
        file.write_all(&(base_const_count as u64).to_le_bytes())?;
        file.write_all(&xxh3_128(&payload).to_le_bytes())?;
        file.write_all(&payload)
    });
}

/// Finish the background `init.image` write before process exit: join its thread, or run a
/// write that is still queued on this thread.
pub(crate) fn flush_pending_write() {
    match PENDING_IMAGE_WRITE.with(|cell| cell.borrow_mut().take()) {
        Some(PendingImageWrite::Running(handle)) => {
            let _ = handle.join();
        }
        Some(PendingImageWrite::Queued(write)) => write(),
        None => {}
    }
}

/// Main loop idle callback: move a queued `init.image` write to its thread.
fn start_queued_write() {
    if let Some(PendingImageWrite::Queued(write)) =
        PENDING_IMAGE_WRITE.with(|cell| cell.borrow_mut().take())
    {
        spawn_image_write(write);
    }
}

fn spawn_image_write(write: Box<dyn FnOnce() + Send>) {
    match std::thread::Builder::new()
        .name("rvi-image-write".to_owned())
        .spawn(write)
    {
        Ok(handle) => {
            THREADS_STARTED.fetch_add(1, Ordering::Relaxed);
            PENDING_IMAGE_WRITE
                .with(|cell| *cell.borrow_mut() = Some(PendingImageWrite::Running(handle)));
        }
        Err(err) => trace_cache_skip(&err),
    }
}

struct ReplayGuard;
impl Drop for ReplayGuard {
    fn drop(&mut self) {
        STARTUP_SOURCED_REPLAY.with(|cell| cell.borrow_mut().clear());
    }
}

struct RecordGuard;
impl Drop for RecordGuard {
    fn drop(&mut self) {
        STARTUP_SOURCED_RECORD.with(|cell| {
            let _ = cell.borrow_mut().take();
        });
    }
}

/// Replay or record a Steel file sourced re-entrantly during `init.scm` execution
/// (e.g. `colors/*.scm`), so warm startup avoids recompiling and loading the cold section.
///
/// # Safety
/// `vm` must be a valid pointer to the active suspended `VmCore` on this thread.
pub(super) unsafe fn try_eval_startup_sourced(
    vm: *mut VmCore,
    src: &str,
    path: &Path,
) -> Option<Result<SteelVal, SteelErr>> {
    let hash = xxh3_128(src.as_bytes()).to_le_bytes();
    let replay_hit = STARTUP_SOURCED_REPLAY.with(|cell| {
        let list = cell.borrow();
        list.iter()
            .find(|entry| entry.path == path && entry.content_hash == hash)
            .cloned()
    });
    if let Some(entry) = replay_hit {
        let (instructions, spans) = entry.to_vm_parts();
        // SAFETY: caller guarantees `vm` is the active suspended VmCore on this thread.
        return Some(unsafe {
            (*vm).run_instructions_reentrant(instructions, spans, &entry.symbol_map_adds)
        });
    }

    let recording = STARTUP_SOURCED_RECORD.with(|cell| cell.borrow().is_some());
    if !recording {
        return None;
    }

    // SAFETY: caller guarantees `vm` is the active suspended VmCore on this thread.
    let compiled =
        unsafe { (*vm).compile_file_reentrant_with_adds(src.to_owned(), Some(path.to_path_buf())) };
    let (executable, adds, requires) = match compiled {
        Ok(parts) => parts,
        Err(err) => return Some(Err(err)),
    };
    let entry =
        StartupSourcedFile::from_executable(path.to_path_buf(), hash, &executable, adds.clone());
    let (instructions, spans) = entry.to_vm_parts();
    STARTUP_SOURCED_RECORD.with(|cell| {
        if let Some((files, reqs)) = cell.borrow_mut().as_mut() {
            files.push(entry);
            reqs.extend(requires);
        }
    });
    // `compile_file_reentrant_with_adds` already populated `symbol_map`; pass `&[]` for adds.
    // SAFETY: caller guarantees `vm` is the active suspended VmCore on this thread.
    Some(unsafe { (*vm).run_instructions_reentrant(instructions, spans, &[]) })
}

pub(crate) struct StartupCacheScope(bool);

impl Drop for StartupCacheScope {
    fn drop(&mut self) {
        exit_startup_cache_scope(self.0);
    }
}

pub(crate) fn enter_startup_cache_scope() -> bool {
    CONFIG_STARTUP.replace(true)
}

pub(crate) fn exit_startup_cache_scope(prev: bool) {
    CONFIG_STARTUP.set(prev);
    if !prev && runtime::is_initialized() {
        // Warm startup already holds a verified open File handle in `pending_cold_startup`;
        // cold startup leaves `rvi-image-write` async and preserves live module/macro/source
        // state while still dropping transient scratch tables and shrinking SymbolMap.
        runtime::drop_compiler_state_after_init();
    }
}

pub(crate) fn startup_cache_scope() -> StartupCacheScope {
    StartupCacheScope(enter_startup_cache_scope())
}

pub(super) fn should_cache() -> bool {
    CONFIG_STARTUP.get() && !runtime::is_initialized()
}

fn absolute_or_none(path: PathBuf) -> Option<PathBuf> {
    path.is_absolute().then_some(path)
}

fn cache_subpath(subpath: &CStr) -> Option<PathBuf> {
    // Unit tests must never read or write the user's real `~/.cache/rvim` (or create a literal
    // `~/` directory when `init_homedir()` has not run).
    #[cfg(test)]
    {
        let _ = subpath;
        None
    }
    #[cfg(not(test))]
    {
        // SAFETY: Steel startup runs on the main editor thread. The helper returns
        // an owned NUL-terminated path that is freed with xfree.
        let raw = unsafe {
            crate::environment::stdpaths::entry_stdpaths_user_cache_subpath(subpath.as_ptr().cast())
        };
        if raw.is_null() {
            return None;
        }
        // SAFETY: raw was null-checked and the path is copied before it is freed.
        let path = unsafe {
            let bytes = CStr::from_ptr(raw.cast()).to_bytes();
            let path = PathBuf::from(OsStr::from_bytes(bytes));
            crate::allocation::xfree(raw.cast());
            path
        };
        absolute_or_none(path)
    }
}

/// `$XDG_CACHE_HOME/rvim/steel`, or a private per-user directory when that one cannot be
/// written (a read-only home), so only the first launch compiles the config.
fn steel_cache_dir() -> Option<PathBuf> {
    steel_cache().map(|(dir, _)| dir.clone())
}

/// Whether startup can store images at all: false when neither the cache dir nor the
/// fallback accepts files, so encoding and writing them is wasted on every launch.
fn cache_writable() -> bool {
    steel_cache().is_some_and(|&(_, writable)| writable)
}

fn steel_cache() -> Option<&'static (PathBuf, bool)> {
    static DIR: std::sync::OnceLock<Option<(PathBuf, bool)>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = cache_subpath(c"steel")?;
        if writable_dir(&dir) {
            return Some((dir, true));
        }
        Some(fallback_cache_dir().map_or((dir, false), |fallback| (fallback, true)))
    })
    .as_ref()
}

/// Whether `dir`, or the nearest existing directory above it, accepts new files.
fn writable_dir(dir: &Path) -> bool {
    const W_OK_X_OK: i32 = 2 | 1;
    let Some(existing) = dir.ancestors().find(|p| p.is_dir()) else {
        return false;
    };
    CString::new(existing.as_os_str().as_bytes())
        .is_ok_and(|c_path| crate::runtime_rs::uv::fs::access(&c_path, W_OK_X_OK).is_ok())
}

/// `$XDG_RUNTIME_DIR/rvim-<uid>/steel`, else `$TMPDIR/rvim-<uid>/steel`. The `rvim-<uid>`
/// directory must be a real directory owned by this user and closed to others, since images
/// hold code that startup runs.
fn fallback_cache_dir() -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let uid = crate::runtime_rs::uv::os::getuid();
    let private = base.join(format!("rvim-{uid}"));
    let _ = fs::DirBuilder::new().mode(0o700).create(&private);
    let meta = fs::symlink_metadata(&private).ok()?;
    (meta.is_dir() && meta.uid() == uid && meta.mode() & 0o077 == 0).then(|| private.join("steel"))
}

fn append_compiler_env(inputs: &mut Vec<u8>) {
    for name in [
        "STEEL_HOME",
        "STEEL_MODULE_INLINE",
        "STEEL_CLOSURE_LIFTING",
        "STEEL_INLINE",
        "STEEL_INLINE_RECURSIVE",
    ] {
        let value = std::env::var_os(name);
        inputs.push(u8::from(value.is_some()));
        let value = value.as_deref().map(OsStrExt::as_bytes).unwrap_or(&[]);
        inputs.extend_from_slice(&(value.len() as u64).to_le_bytes());
        inputs.extend_from_slice(value);
    }
}

pub(crate) const BINDER_METHOD_GLOBAL: &str = "rvim/%bind-method";
pub(crate) const BINDER_FOREIGN_GLOBAL: &str = "rvim/%foreign-factory";

const RVIM_PRELUDE_BINDERS: &str = "\n\
(define rvim/%bind-method (lambda (invoke method value) (lambda args (invoke method value args))))\n\
(define rvim/%foreign-factory (lambda (handle invoke) (lambda args (invoke handle args))))\n";

fn prelude_cache_key() -> [u8; 16] {
    let mut inputs = Vec::new();
    for item in [
        CACHE_ABI.as_bytes(),
        b"steel::PRELUDE".as_slice(),
        steel::PRELUDE.as_bytes(),
        RVIM_PRELUDE_BINDERS.as_bytes(),
    ] {
        inputs.extend_from_slice(&(item.len() as u64).to_le_bytes());
        inputs.extend_from_slice(item);
    }
    append_compiler_env(&mut inputs);
    StartupProgramImage::content_hash(&inputs)
}

fn cache_key(path: &Path, source: &str) -> Option<[u8; 16]> {
    let resolved = path.canonicalize().ok()?;
    let mut inputs = Vec::new();
    for item in [
        CACHE_ABI.as_bytes(),
        path.as_os_str().as_bytes(),
        resolved.as_os_str().as_bytes(),
        source.as_bytes(),
    ] {
        inputs.extend_from_slice(&(item.len() as u64).to_le_bytes());
        inputs.extend_from_slice(item);
    }
    append_compiler_env(&mut inputs);
    Some(StartupProgramImage::content_hash(&inputs))
}

struct MmapImage {
    ptr: *mut std::ffi::c_void,
    len: usize,
}

// SAFETY: `MmapImage` holds a read-only `PROT_READ | MAP_PRIVATE` mapping whose bytes
// are immutable for the lifetime of the mapping; `munmap` runs only in `Drop`.
unsafe impl Send for MmapImage {}
unsafe impl Sync for MmapImage {}

impl MmapImage {
    /// Map `len` bytes of `file` from `offset`, which must be page-aligned.
    fn map(file: &File, offset: u64, len: usize) -> Option<Self> {
        if len == 0 {
            return None;
        }
        use std::os::unix::io::AsRawFd;
        const PROT_READ: std::ffi::c_int = 0x01;
        const MAP_PRIVATE: std::ffi::c_int = 0x02;
        // SAFETY: `file` is a valid open descriptor holding `offset + len` bytes, `len > 0`
        // and `offset` is page-aligned; read-only private mapping.
        let ptr = unsafe {
            crate::ffi::libc_ext::mmap(
                std::ptr::null_mut(),
                len,
                PROT_READ,
                MAP_PRIVATE,
                file.as_raw_fd(),
                i64::try_from(offset).ok()?,
            )
        };
        if ptr.is_null() || ptr as usize == usize::MAX {
            return None;
        }
        Some(Self { ptr, len })
    }
}

impl AsRef<[u8]> for MmapImage {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        // SAFETY: `self.ptr` is valid for `self.len` immutable bytes until `Drop`.
        unsafe { std::slice::from_raw_parts(self.ptr.cast::<u8>(), self.len) }
    }
}

impl Drop for MmapImage {
    fn drop(&mut self) {
        // SAFETY: `(self.ptr, self.len)` came from a successful `mmap` in `Self::map`.
        unsafe {
            let _ = crate::ffi::libc_ext::munmap(self.ptr, self.len);
        }
    }
}

#[cold]
#[inline(never)]
fn make_cold_loader(
    file: File,
    base: u64,
    cold_offset: u64,
    cold_len: u64,
    cold_xxh3: [u8; 16],
    file_metadata: Vec<(PathBuf, SystemTime)>,
) -> PendingColdLoader {
    Arc::new(move || {
        crate::startup::trace_steel_startup(c"Steel cold image load");
        let off = cold_offset as usize;
        let len = cold_len as usize;
        let end = off.checked_add(len).ok_or_else(|| {
            SteelErr::new(
                steel::rerrs::ErrorKind::Generic,
                "startup cold image: range overflow".to_owned(),
            )
        })?;
        // Re-check current inode length before mapping: if an external writer truncated
        // the file in place, mapping past EOF and reading would raise SIGBUS.
        let cur_len = file
            .metadata()
            .map_err(|err| {
                SteelErr::new(
                    steel::rerrs::ErrorKind::Generic,
                    format!("startup cold image: {err}"),
                )
            })?
            .len();
        if cur_len < base + end as u64 {
            return Err(SteelErr::new(
                steel::rerrs::ErrorKind::Generic,
                "startup cold image: truncated".to_owned(),
            ));
        }
        // Map the file on demand so warm startup retains zero file-backed pages,
        // while cold decode avoids allocating a multi-MiB heap read buffer and
        // unmaps immediately on return (re-callable / idempotent for A4 re-arm).
        // Fall back to `pread` if `mmap` is unavailable.
        let mapped = MmapImage::map(&file, base, end);
        let fallback_buf;
        let cold_bytes: &[u8] = if let Some(ref m) = mapped {
            &m.as_ref()[off..end]
        } else {
            let mut buf = vec![0u8; len];
            file.read_exact_at(&mut buf, base + cold_offset)
                .map_err(|err| {
                    SteelErr::new(
                        steel::rerrs::ErrorKind::Generic,
                        format!("startup cold image: {err}"),
                    )
                })?;
            fallback_buf = buf;
            &fallback_buf
        };
        if xxh3_128(cold_bytes).to_le_bytes() != cold_xxh3 {
            return Err(SteelErr::new(
                steel::rerrs::ErrorKind::Generic,
                "startup cold image: checksum mismatch".to_owned(),
            ));
        }
        let mut cold = StartupColdImage::from_bytes(cold_bytes)?;
        cold.set_file_metadata(file_metadata.iter().cloned());
        Ok(cold)
    })
}

/// Where an image's bytes are: a whole file, or a window of this binary (`embedded_images`).
struct ImageWindow {
    file: File,
    base: u64,
    len: u64,
    /// Set for a file of its own: its mtime guards dependency stats and `cache_gc` marks it.
    meta: Option<fs::Metadata>,
}

impl ImageWindow {
    fn open(path: &Path) -> Option<Self> {
        let file = File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        Some(Self {
            len: meta.len(),
            file,
            base: 0,
            meta: Some(meta),
        })
    }

    /// The shipped image `name`: from this binary when it embeds one, else the file beside
    /// `rvim.image` in the runtime. `REOVIM_STEEL_RUNTIME_IMAGE` overrides both.
    fn shipped(name: &str) -> Option<Self> {
        super::snapshot::set_portable_root();
        if std::env::var_os("REOVIM_STEEL_RUNTIME_IMAGE").is_none()
            && let Some((file, base, len)) = super::embedded_images::image(name)
        {
            return Some(Self {
                file,
                base,
                len,
                meta: None,
            });
        }
        Self::open(&runtime_image_path()?.with_file_name(name))
    }
}

struct SplitHotRead {
    file: File,
    base: u64,
    image_mtime: Option<(u64, u32)>,
    hot: StartupHotImage,
    cold_offset: u64,
    cold_len: u64,
    cold_xxh3: [u8; 16],
    /// Metadata of the dependency files, when the image's file table was checked.
    checked_files: Option<Vec<(PathBuf, SystemTime)>>,
}

/// The table after an image's header: the runtime root the image was written under (empty for
/// an image written under the portable root marker), then per dependency file its path, content
/// hash and stat, so a stale image is rejected before its hot section is mapped or decoded.
fn encode_table(root: &str, files: &[DependencyFile]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(root.len() as u32).to_le_bytes());
    out.extend_from_slice(root.as_bytes());
    for (path, hash, stat) in files {
        let path = path.as_os_str().as_bytes();
        out.extend_from_slice(&(path.len() as u32).to_le_bytes());
        out.extend_from_slice(path);
        out.extend_from_slice(hash);
        let (size, secs, nanos) = stat.unwrap_or_default();
        out.push(u8::from(stat.is_some()));
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&secs.to_le_bytes());
        out.extend_from_slice(&nanos.to_le_bytes());
    }
    out
}

/// Adopts the table's root (see `adopt_image_root`) and returns its dependency files.
fn decode_table(mut bytes: &[u8]) -> Option<Vec<DependencyFile>> {
    fn take<'a>(bytes: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
        let (head, rest) = bytes.split_at_checked(len)?;
        *bytes = rest;
        Some(head)
    }
    fn take_u32(bytes: &mut &[u8]) -> Option<usize> {
        Some(u32::from_le_bytes(take(bytes, 4)?.try_into().ok()?) as usize)
    }
    let root_len = take_u32(&mut bytes)?;
    adopt_image_root(std::str::from_utf8(take(&mut bytes, root_len)?).ok()?);
    let mut files = Vec::new();
    while !bytes.is_empty() {
        let len = take_u32(&mut bytes)?;
        let path = take(&mut bytes, len)?;
        let path =
            rebase(path).map_or_else(|| PathBuf::from(OsStr::from_bytes(path)), PathBuf::from);
        let hash = take(&mut bytes, 16)?.try_into().ok()?;
        let has_stat = take(&mut bytes, 1)?[0] != 0;
        let size = u64::from_le_bytes(take(&mut bytes, 8)?.try_into().ok()?);
        let secs = u64::from_le_bytes(take(&mut bytes, 8)?.try_into().ok()?);
        let nanos = u32::from_le_bytes(take(&mut bytes, 4)?.try_into().ok()?);
        files.push((path, hash, has_stat.then_some((size, secs, nanos))));
    }
    Some(files)
}

/// Reads and checks the table at `offset`, right after the header; `None` when it is damaged.
fn read_table(
    file: &File,
    offset: u64,
    header: &[u8],
    table_len: u64,
) -> Option<Vec<DependencyFile>> {
    let mut table = vec![0u8; usize::try_from(table_len).ok()?];
    file.read_exact_at(&mut table, offset).ok()?;
    if xxh3_128(&table).to_le_bytes() != header[71..87] {
        return None;
    }
    decode_table(&table)
}

fn read_split_hot(window: ImageWindow, key: [u8; 16], lazy_spans: bool) -> Option<SplitHotRead> {
    let ImageWindow {
        file,
        base,
        len: file_len,
        meta,
    } = window;
    let image_mtime = meta
        .as_ref()
        .and_then(|meta| meta.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| (d.as_secs(), d.subsec_nanos()));
    if !(HEADER_LEN..=MAX_IMAGE_BYTES).contains(&file_len) {
        return None;
    }
    let mut header = [0u8; HEADER_LEN as usize];
    file.read_exact_at(&mut header, base).ok()?;
    if &header[..7] != MAGIC || header[7..23] != key {
        return None;
    }
    if let Some(meta) = &meta {
        cache_gc::mark_used(&file, meta);
    }
    let hot_len = u64::from_le_bytes(header[23..31].try_into().ok()?);
    let hot_xxh3: [u8; 16] = header[31..47].try_into().ok()?;
    let cold_xxh3: [u8; 16] = header[47..63].try_into().ok()?;
    let files_len = u64::from_le_bytes(header[63..71].try_into().ok()?);
    let spans_len = u64::from_le_bytes(header[87..95].try_into().ok()?);
    let spans_xxh3: [u8; 16] = header[95..111].try_into().ok()?;
    let hot_offset = HEADER_LEN.checked_add(files_len)?;
    let payload_len = file_len.checked_sub(hot_offset)?;
    if hot_len == 0 || hot_len >= payload_len || spans_len >= hot_len {
        return None;
    }
    let checked_files = if files_len == 0 {
        None
    } else {
        let files = read_table(&file, base + HEADER_LEN, &header, files_len)?;
        if files.is_empty() {
            None
        } else {
            let matched = dependency_files_match(
                image_mtime,
                files
                    .iter()
                    .map(|(path, hash, stat)| (path.as_path(), *hash, *stat)),
            );
            if matched.is_none() {
                crate::startup::trace_steel_startup(c"Steel image stale before decode");
            }
            Some(matched?)
        }
    };
    let cold_offset = hot_offset + hot_len;
    let cold_len = payload_len - hot_len;
    let spans_offset = cold_offset - spans_len;

    fn make_lazy_spans_loader(
        spans_file: File,
        hot_offset: u64,
        spans_xxh3: [u8; 16],
    ) -> impl FnMut(SpanTable, usize, usize) -> steel::steel_vm::engine::LazySpansLoader {
        let spans_file = Arc::new(spans_file);
        move |table: SpanTable,
              spans_rel: usize,
              spans_len: usize|
              -> steel::steel_vm::engine::LazySpansLoader {
            let spans_abs = hot_offset + spans_rel as u64;
            let spans_file = Arc::clone(&spans_file);
            Arc::new(move |only| {
                let mut read_at = |offset: usize, buf: &mut [u8]| {
                    spans_file.read_exact_at(buf, spans_abs + offset as u64)
                };
                // One chunk (an error location) reads only the blocks that hold it.
                if let Some(only) = only
                    && !table.blocks.is_empty()
                {
                    return load_span_chunk(&table, spans_len, only, &mut read_at);
                }
                let mut rle = vec![0u8; spans_len];
                read_at(0, &mut rle).map_err(|err| {
                    SteelErr::new(
                        steel::rerrs::ErrorKind::Generic,
                        format!("startup lazy spans: {err}"),
                    )
                })?;
                if xxh3_128(&rle).to_le_bytes() != spans_xxh3 {
                    return Err(SteelErr::new(
                        steel::rerrs::ErrorKind::Generic,
                        "startup lazy spans: checksum mismatch".to_owned(),
                    ));
                }
                steel::steel_vm::engine::unpack_spans_rle_select(&table.chunk_lens, &rle, only)
            })
        }
    }

    // Map ONLY [0, spans_offset) with lazy spans, else [0, cold_offset): span and cold
    // pages are never mapped or faulted, and the hot mapping is unmapped as soon as
    // `StartupHotImage` is dropped after `run_prepared_startup_hot_image`. Fall back to
    // `pread` if `mmap` fails.
    let spans_file = if lazy_spans {
        file.try_clone().ok()
    } else {
        None
    };
    let map_end = if spans_file.is_some() {
        spans_offset
    } else {
        cold_offset
    };
    let hot = if let Some(mapped) = MmapImage::map(&file, base, map_end as usize).map(Arc::new) {
        let mapped_hot = &mapped.as_ref().as_ref()[hot_offset as usize..];
        let (head, spans) = mapped_hot.split_at((spans_offset - hot_offset) as usize);
        if xxh3_128(head).to_le_bytes() != hot_xxh3
            || (spans_file.is_none() && xxh3_128(spans).to_le_bytes() != spans_xxh3)
        {
            return None;
        }
        let backing: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::clone(&mapped) as _;
        let mapped_len = mapped_hot.len();
        if let Some(spans_file) = spans_file {
            let mut mk = make_lazy_spans_loader(spans_file, base + hot_offset, spans_xxh3);
            StartupHotImage::from_mapped_bytes_lazy_spans(
                backing,
                hot_offset as usize,
                mapped_len,
                Some(&mut mk),
            )
            .ok()?
        } else {
            StartupHotImage::from_mapped_bytes(backing, hot_offset as usize, mapped_len).ok()?
        }
    } else {
        let mut hot_buf = vec![0u8; hot_len as usize];
        file.read_exact_at(&mut hot_buf, base + hot_offset).ok()?;
        let (head, spans) = hot_buf.split_at((spans_offset - hot_offset) as usize);
        if xxh3_128(head).to_le_bytes() != hot_xxh3 || xxh3_128(spans).to_le_bytes() != spans_xxh3 {
            return None;
        }
        if let Some(spans_file) = spans_file {
            let mk = make_lazy_spans_loader(spans_file, base + hot_offset, spans_xxh3);
            StartupHotImage::from_bytes_lazy_spans(&hot_buf, mk).ok()?
        } else {
            StartupHotImage::from_bytes(&hot_buf).ok()?
        }
    };
    Some(SplitHotRead {
        file,
        base,
        image_mtime,
        hot,
        cold_offset,
        cold_len,
        cold_xxh3,
        checked_files,
    })
}

fn read_image(path: &Path, key: [u8; 16]) -> Option<(StartupHotImage, PendingColdLoader)> {
    read_image_inner(ImageWindow::open(path)?, key, true)
}

fn read_image_inner(
    window: ImageWindow,
    key: [u8; 16],
    lazy_spans: bool,
) -> Option<(StartupHotImage, PendingColdLoader)> {
    let SplitHotRead {
        file,
        base,
        image_mtime,
        hot,
        cold_offset,
        cold_len,
        cold_xxh3,
        checked_files,
    } = read_split_hot(window, key, lazy_spans)?;
    // SAFETY: Startup has initialized runtimepath and this runs on the editor thread.
    let roots = unsafe { crate::runtime::steel_loader::runtimepath_roots() };
    let mut runtime_paths = HashMap::new();
    let mut canonical_paths = HashMap::new();
    let mut resolve = |require: &StartupRequire| {
        let resolved = runtime_paths
            .entry(require.spec.clone())
            .or_insert_with(|| {
                roots.as_deref().and_then(|roots| {
                    crate::runtime::steel_loader::resolve_module_in_roots(roots, &require.spec)
                })
            });
        let candidate = resolved.clone().or_else(|| {
            let path = Path::new(&require.spec);
            require.requester.parent().map(|parent| parent.join(path))
        })?;
        canonical_paths
            .entry(candidate)
            .or_insert_with_key(|path| path.canonicalize().ok())
            .clone()
    };
    let file_metadata = match checked_files {
        Some(files) => hot.requires_match(&mut resolve).then_some(files)?,
        None => hot.dependencies_match(image_mtime, &mut resolve)?,
    };
    let cold_loader = make_cold_loader(file, base, cold_offset, cold_len, cold_xxh3, file_metadata);
    Some((hot, cold_loader))
}

static ATOMIC_TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

#[cold]
#[inline(never)]
fn write_atomic(
    path: &Path,
    write_body: &mut dyn FnMut(&mut File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("tmp-{}-{seq}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = write_body(&mut file).and_then(|()| {
        drop(file);
        fs::rename(&tmp, path)
    });
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cold]
#[inline(never)]
fn write_split_file(
    path: &Path,
    magic: &[u8],
    key: [u8; 16],
    hot: &[u8],
    cold: &[u8],
    table: &[u8],
) -> std::io::Result<()> {
    write_atomic(path, &mut |file| {
        file.write_all(magic)?;
        file.write_all(&key)?;
        file.write_all(&(hot.len() as u64).to_le_bytes())?;
        file.write_all(&xxh3_128(hot).to_le_bytes())?;
        file.write_all(&xxh3_128(cold).to_le_bytes())?;
        file.write_all(&(table.len() as u64).to_le_bytes())?;
        file.write_all(&xxh3_128(table).to_le_bytes())?;
        file.write_all(table)?;
        file.write_all(hot)?;
        file.write_all(cold)
    })
}

#[cold]
#[inline(never)]
fn write_image(
    path: &Path,
    key: [u8; 16],
    hot: &[u8],
    cold: &[u8],
    root: &str,
    files: &[DependencyFile],
) -> std::io::Result<()> {
    let table = encode_table(root, files);
    let spans_len = StartupHotImage::trailing_spans_len(hot).unwrap_or(0);
    let (head, spans) = hot.split_at(hot.len() - spans_len);
    write_atomic(path, &mut |file| {
        file.write_all(MAGIC)?;
        file.write_all(&key)?;
        file.write_all(&(hot.len() as u64).to_le_bytes())?;
        file.write_all(&xxh3_128(head).to_le_bytes())?;
        file.write_all(&xxh3_128(cold).to_le_bytes())?;
        file.write_all(&(table.len() as u64).to_le_bytes())?;
        file.write_all(&xxh3_128(&table).to_le_bytes())?;
        file.write_all(&(spans_len as u64).to_le_bytes())?;
        file.write_all(&xxh3_128(spans).to_le_bytes())?;
        file.write_all(&table)?;
        file.write_all(hot)?;
        file.write_all(cold)
    })
}

/// Appends the built-in plugin module to the startup compile unit, after the user's forms so
/// their source spans are unchanged. Skipped unless the module 'runtimepath' resolves is the
/// source this binary embeds: a stale runtime directory must not break `init.scm`. Also skipped
/// when `init.scm` does not parse on its own, so an unclosed string, list, or block comment
/// reports the same error it would without the appended forms.
fn with_builtin_plugins(mut source: String) -> String {
    if steel::parser::parser::Parser::parse(&source).is_err() {
        return source;
    }
    // SAFETY: Startup has initialized runtimepath and this runs on the editor thread.
    let roots = unsafe { crate::runtime::steel_loader::runtimepath_roots() };
    let append_if_matching =
        |source: &mut String, module: &str, embedded: &str, entry: &str, register_fn: &str| {
            let found = roots
                .as_deref()
                .and_then(|roots| {
                    crate::runtime::steel_loader::resolve_module_in_roots(roots, module)
                })
                .and_then(|path| fs::read(path).ok())
                .is_some_and(|bytes| bytes == embedded.as_bytes());
            if found {
                source.push_str(&format!(
                    "\n(require \"{module}\")\n(define {entry} {register_fn})\n",
                ));
            }
        };
    append_if_matching(
        &mut source,
        super::BUILTIN_PLUGINS_MODULE,
        super::BUILTIN_PLUGINS_SCM,
        super::BUILTIN_PLUGINS_ENTRY,
        "rvim/builtin-plugins-register!",
    );
    append_if_matching(
        &mut source,
        super::BUILTIN_FTPLUGINS_MODULE,
        super::BUILTIN_FTPLUGINS_SCM,
        super::BUILTIN_FTPLUGINS_ENTRY,
        "rvim/builtin-ftplugins-register!",
    );
    source
}

fn prelude_source() -> &'static str {
    static SOURCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SOURCE.get_or_init(|| {
        let mut s = String::with_capacity(steel::PRELUDE.len() + RVIM_PRELUDE_BINDERS.len());
        s.push_str(steel::PRELUDE);
        s.push_str(RVIM_PRELUDE_BINDERS);
        s
    })
}

/// Restore the prelude from `window`, or `None` when it is stale.
fn run_prelude_image(
    engine: &mut steel::steel_vm::engine::Engine,
    window: ImageWindow,
    key: [u8; 16],
    trace: &CStr,
) -> Option<Result<(), SteelErr>> {
    let SplitHotRead {
        file,
        base,
        hot,
        cold_offset,
        cold_len,
        cold_xxh3,
        ..
    } = read_split_hot(window, key, true)?;
    if !engine.prepare_startup_hot_image(&hot) {
        return None;
    }
    crate::startup::trace_steel_startup(trace);
    let cold_loader = make_cold_loader(file, base, cold_offset, cold_len, cold_xxh3, Vec::new());
    Some(
        engine
            .run_prepared_prelude_hot_image(hot, cold_loader)
            .map(drop),
    )
}

pub(super) fn eval_prelude(engine: &mut steel::steel_vm::engine::Engine) -> Result<(), SteelErr> {
    let Some(dir) = steel_cache_dir() else {
        return engine
            .compile_and_run_raw_program(prelude_source())
            .map(drop);
    };
    let key = prelude_cache_key();
    let cache = cache_gc::slot_path(&dir, "prelude", key);
    if let Some(window) = ImageWindow::open(&cache)
        && let Some(ran) = run_prelude_image(engine, window, key, c"Steel prelude image hit")
    {
        return ran;
    }
    // Shipped beside `rvim.image` or inside the binary; its key must match this binary.
    if let Some(window) = ImageWindow::shipped("prelude.image")
        && let Some(ran) =
            run_prelude_image(engine, window, key, c"Steel prelude runtime image hit")
    {
        return ran;
    }
    crate::startup::trace_steel_startup(c"Steel prelude compile");
    let program = engine.compile_startup_source(prelude_source())?;
    if !cache_writable() {
        return engine.run_compiled_startup(program).map(drop);
    }
    let encoded = engine.encode_prelude_program_split(&program);
    engine.run_compiled_startup(program)?;
    if let Ok((hot, cold)) = encoded
        && HEADER_LEN + hot.len() as u64 + cold.len() as u64 <= MAX_IMAGE_BYTES
    {
        let _ = write_image(&cache, key, &hot, &cold, "", &[]);
        cache_gc::evict_slots(&dir, "prelude");
    }
    Ok(())
}

fn runtime_image_key() -> [u8; 16] {
    let mut inputs = Vec::new();
    let tag = b"rvim-runtime-base-v1";
    for item in [tag.as_slice(), CACHE_ABI.as_bytes()] {
        inputs.extend_from_slice(&(item.len() as u64).to_le_bytes());
        inputs.extend_from_slice(item);
    }
    for name in [
        "STEEL_HOME",
        "STEEL_MODULE_INLINE",
        "STEEL_CLOSURE_LIFTING",
        "STEEL_INLINE",
        "STEEL_INLINE_RECURSIVE",
    ] {
        let value = std::env::var_os(name);
        inputs.push(u8::from(value.is_some()));
        let value = value.as_deref().map(OsStrExt::as_bytes).unwrap_or(&[]);
        inputs.extend_from_slice(&(value.len() as u64).to_le_bytes());
        inputs.extend_from_slice(value);
    }
    StartupProgramImage::content_hash(&inputs)
}

fn runtime_image_path() -> Option<PathBuf> {
    super::snapshot::set_portable_root();
    if let Some(val) = std::env::var_os("REOVIM_STEEL_RUNTIME_IMAGE") {
        if val == "0" || val.is_empty() {
            return None;
        }
        let p = PathBuf::from(val);
        return p.is_file().then_some(p);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(bin_dir) = exe.parent()
        && let Some(prefix) = bin_dir.parent()
    {
        for rel in [
            "runtime/scm/rvim.image",
            "share/nvim/runtime/scm/rvim.image",
        ] {
            let candidate = prefix.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Some(rt) = std::env::var_os("VIMRUNTIME") {
        let candidate = PathBuf::from(rt).join("scm/rvim.image");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// A runtime module's key names it under the portable root, so an update into a new
/// directory keeps its image.
fn mod_cache_key(canonical_mod: &Path) -> [u8; 16] {
    let portable = canonical_mod.to_str().map(portable_path);
    let path = portable
        .as_deref()
        .map_or(canonical_mod.as_os_str().as_bytes(), str::as_bytes);
    let mut inputs = Vec::new();
    for item in [CACHE_ABI.as_bytes(), path] {
        inputs.extend_from_slice(&(item.len() as u64).to_le_bytes());
        inputs.extend_from_slice(item);
    }
    StartupProgramImage::content_hash(&inputs)
}

fn mod_cache_path(mods_dir: &Path, mod_key: [u8; 16]) -> PathBuf {
    mods_dir.join(format!("{:032x}.mod", u128::from_le_bytes(mod_key)))
}

/// A shared helper's image: its own key, so it never replaces the image of a unit that
/// requires the same module.
fn helper_cache_key(helper: &Path) -> [u8; 16] {
    mod_cache_key(&helper.join("#helper"))
}

/// Shared helpers a cold start compiled ahead of the run of top-level requires that starts at
/// unit `run_start` of `init`, one canonical path per line, in the order they ran.
fn helper_list_path(mods_dir: &Path, init: &Path, run_start: usize) -> PathBuf {
    let key = mod_cache_key(&init.join(format!("#helpers-{run_start}")));
    mods_dir.join(format!("{:032x}.helpers", u128::from_le_bytes(key)))
}

#[cold]
#[inline(never)]
fn write_helper_list(list_path: &Path, helpers: &[PathBuf]) {
    if !cache_writable() {
        return;
    }
    if helpers.is_empty() {
        let _ = fs::remove_file(list_path);
        return;
    }
    let mut body = Vec::new();
    for helper in helpers {
        match helper.to_str() {
            Some(helper) => body.extend_from_slice(portable_path(helper).as_bytes()),
            None => body.extend_from_slice(helper.as_os_str().as_bytes()),
        }
        body.push(b'\n');
    }
    let _ = write_atomic(list_path, &mut |file| file.write_all(&body));
}

#[cold]
#[inline(never)]
fn read_helper_list(list_path: &Path) -> Vec<PathBuf> {
    fs::read(list_path)
        .map(|bytes| {
            bytes
                .split(|&b| b == b'\n')
                .filter(|line| !line.is_empty())
                .map(|line| {
                    rebase(line)
                        .map_or_else(|| PathBuf::from(OsStr::from_bytes(line)), PathBuf::from)
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Clone)]
struct ModColdRef {
    path: PathBuf,
    offset: u64,
    len: u64,
    xxh3: [u8; 16],
}

struct ModHotRead {
    hot: RelocatableModuleHot,
    mtime: Option<(u64, u32)>,
    cold_ref: ModColdRef,
}

#[cold]
#[inline(never)]
fn read_mod_hot(path: &Path, key: [u8; 16]) -> Option<ModHotRead> {
    let mut file = File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    let file_len = meta.len();
    if !(MOD_HEADER_LEN as u64..=MAX_MOD_BYTES).contains(&file_len) {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| (d.as_secs(), d.subsec_nanos()));
    let mut header = [0u8; MOD_HEADER_LEN];
    file.read_exact(&mut header).ok()?;
    if &header[..7] != MOD_MAGIC || header[7..23] != key {
        return None;
    }
    cache_gc::mark_used(&file, &meta);
    let hot_len = u64::from_le_bytes(header[23..31].try_into().ok()?);
    let table_len = u64::from_le_bytes(header[63..71].try_into().ok()?);
    read_table(&file, MOD_HEADER_LEN as u64, &header, table_len)?;
    let hot_offset = (MOD_HEADER_LEN as u64).checked_add(table_len)?;
    let cold_offset = hot_offset.checked_add(hot_len)?;
    if cold_offset > file_len {
        return None;
    }
    let hot_xxh3: [u8; 16] = header[31..47].try_into().ok()?;
    let cold_xxh3: [u8; 16] = header[47..63].try_into().ok()?;
    let mut hot_bytes = vec![0u8; hot_len as usize];
    file.read_exact_at(&mut hot_bytes, hot_offset).ok()?;
    if xxh3_128(&hot_bytes).to_le_bytes() != hot_xxh3 {
        return None;
    }
    let hot = RelocatableModuleHot::from_bytes(&hot_bytes).ok()?;
    Some(ModHotRead {
        hot,
        mtime,
        cold_ref: ModColdRef {
            path: path.to_path_buf(),
            offset: cold_offset,
            len: file_len - cold_offset,
            xxh3: cold_xxh3,
        },
    })
}

#[cold]
#[inline(never)]
fn read_mod_cold(cold_ref: &ModColdRef) -> Option<RelocatableModuleCold> {
    let file = File::open(&cold_ref.path).ok()?;
    let mut buf = vec![0u8; cold_ref.len as usize];
    file.read_exact_at(&mut buf, cold_ref.offset).ok()?;
    if xxh3_128(&buf).to_le_bytes() != cold_ref.xxh3 {
        return None;
    }
    RelocatableModuleCold::from_bytes(&buf).ok()
}

#[cold]
#[inline(never)]
fn write_mod_image(path: &Path, key: [u8; 16], hot: &[u8], cold: &[u8]) -> std::io::Result<()> {
    let table = encode_table(portable_root().unwrap_or(""), &[]);
    write_split_file(path, MOD_MAGIC, key, hot, cold, &table)
}

/// Reads the cached `mods/` hot sections serially: reader threads lost to the serial loop on
/// both 1 CPU and 10 cores (thread starts for a few small reads).
#[cold]
#[inline(never)]
fn decode_mod_hots(
    items: &[(usize, PathBuf, [u8; 16])],
    run_len: usize,
) -> Vec<Option<ModHotRead>> {
    let mut out: Vec<Option<ModHotRead>> = (0..run_len).map(|_| None).collect();
    for (idx, mpath, mkey) in items {
        out[*idx] = read_mod_hot(mpath, *mkey);
    }
    out
}

struct DeferredColdEntry {
    defined_modules: Vec<PathBuf>,
    has_macros: bool,
}

#[derive(Default)]
struct DeferredColdState {
    providers: DeferredHashMap<[u8; 16]>,
    dep_hashes: DeferredHashMap<[u8; 16]>,
    dep_stats: DeferredHashMap<(u64, u64, u32)>,
    entries: Vec<Option<DeferredColdEntry>>,
    /// Cold sections not applied yet, by entry index. Shared with the loader armed while a unit
    /// runs, which takes them when a compile during the run needs the full compiler state.
    colds: Arc<Mutex<Vec<Option<ModColdRef>>>>,
    by_path: HashMap<PathBuf, usize>,
}

impl DeferredColdState {
    #[cold]
    #[inline(never)]
    fn record(&mut self, canonical: &Path, hot: &RelocatableModuleHot, cold_ref: ModColdRef) {
        let entry_idx = self.entries.len();
        let mut defined_modules = Vec::with_capacity(hot.defined_modules().len());
        for (p, hash) in hot.defined_modules() {
            self.providers.insert(p.clone(), *hash);
            self.by_path.insert(p.clone(), entry_idx);
            defined_modules.push(p.clone());
        }
        self.by_path.insert(canonical.to_path_buf(), entry_idx);
        for &(ref p, md5, stat) in hot.deps() {
            self.dep_hashes.entry(p.clone()).or_insert(md5);
            self.dep_stats.entry(p.clone()).or_insert(stat);
        }
        self.entries.push(Some(DeferredColdEntry {
            defined_modules,
            has_macros: hot.has_macros(),
        }));
        self.colds
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Some(cold_ref));
    }

    #[cold]
    #[inline(never)]
    fn flush_entry(&mut self, idx: usize, engine: &mut steel::steel_vm::engine::Engine) -> bool {
        let Some(entry) = self.entries[idx].take() else {
            return false;
        };
        for p in &entry.defined_modules {
            self.providers.remove(p);
        }
        let cold_ref = self.colds.lock().unwrap_or_else(|e| e.into_inner())[idx].take();
        if let Some(cold) = cold_ref.as_ref().and_then(read_mod_cold) {
            engine.apply_relocatable_module_cold(&cold);
        }
        true
    }

    #[cold]
    #[inline(never)]
    fn flush_transitive_deps(
        &mut self,
        start_file: &Path,
        roots: Option<&[PathBuf]>,
        engine: &mut steel::steel_vm::engine::Engine,
    ) {
        let Some(roots_slice) = roots else {
            return;
        };
        if self.by_path.is_empty() {
            return;
        }
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![start_file.to_path_buf()];
        while let Some(cur) = stack.pop() {
            for spec in scan_file_requires(&cur) {
                if let Some(dep_path) = resolve_require_in_roots(Some(roots_slice), &cur, &spec) {
                    if let Some(&idx) = self.by_path.get(&dep_path) {
                        self.flush_entry(idx, engine);
                    }
                    if seen.insert(dep_path.clone()) {
                        stack.push(dep_path);
                    }
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn flush_for_inline(
        &mut self,
        src: &str,
        requester: &Path,
        roots: Option<&[PathBuf]>,
        engine: &mut steel::steel_vm::engine::Engine,
    ) {
        if self.entries.is_empty() {
            return;
        }
        for idx in 0..self.entries.len() {
            if self.entries[idx].as_ref().is_some_and(|e| e.has_macros) {
                self.flush_entry(idx, engine);
            }
        }
        if let Some(roots_slice) = roots {
            for spec in scan_str_requires(src) {
                if let Some(dep_path) =
                    resolve_require_in_roots(Some(roots_slice), requester, &spec)
                {
                    if let Some(&idx) = self.by_path.get(&dep_path) {
                        self.flush_entry(idx, engine);
                    }
                    self.flush_transitive_deps(&dep_path, Some(roots_slice), engine);
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn flush_all(&mut self, engine: &mut steel::steel_vm::engine::Engine) -> bool {
        let mut any = false;
        for idx in 0..self.entries.len() {
            if self.flush_entry(idx, engine) {
                any = true;
            }
        }
        any
    }

    #[cold]
    #[inline(never)]
    fn remaining_refs(&self) -> Vec<ModColdRef> {
        self.colds
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .flatten()
            .cloned()
            .collect()
    }

    /// Run a unit with the cold sections recorded so far armed: a file the unit compiles while it
    /// runs (`:colorscheme` sourcing `colors/*.scm`) needs the modules it requires in full, and
    /// would otherwise compile them again from source.
    fn run_unit(
        &self,
        engine: &mut steel::steel_vm::engine::Engine,
        prog: &StartupProgram,
    ) -> Result<Vec<SteelVal>, SteelErr> {
        let colds = Arc::clone(&self.colds);
        engine.set_pending_cold_mods(Some(Arc::new(move |compiler| {
            let refs: Vec<ModColdRef> = colds
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter_mut()
                .filter_map(Option::take)
                .collect();
            for r in &refs {
                if let Some(mc) = read_mod_cold(r) {
                    compiler.apply_module_cold(&mc);
                }
            }
        })));
        let result = engine.run_compiled_startup_ref(prog);
        engine.set_pending_cold_mods(None);
        result
    }
}

fn resolve_require_in_roots(
    roots: Option<&[PathBuf]>,
    requester: &Path,
    spec: &str,
) -> Option<PathBuf> {
    let candidate = roots
        .and_then(|r| crate::runtime::steel_loader::resolve_module_in_roots(r, spec))
        .or_else(|| {
            let p = Path::new(spec);
            requester.parent().map(|parent| parent.join(p))
        })?;
    candidate.canonicalize().ok()
}

/// Require resolutions made while validating cached images during one run of requires. A spec
/// from the same directory resolves the same way for every unit, and each resolution
/// canonicalizes the path (`realpath`), so 33 FLASH units repeated it about 300 times.
#[derive(Default)]
struct ResolveMemo(HashMap<(PathBuf, String), Option<PathBuf>>);

impl ResolveMemo {
    fn resolve(
        &mut self,
        roots: Option<&[PathBuf]>,
        requester: &Path,
        spec: &str,
    ) -> Option<PathBuf> {
        let dir = requester.parent().unwrap_or(requester).to_path_buf();
        self.0
            .entry((dir, spec.to_owned()))
            .or_insert_with(|| resolve_require_in_roots(roots, requester, spec))
            .clone()
    }
}

/// Extract literal `(require "spec")` strings for dependency-wave planning and
/// deferred cold-section flushing (correctness is enforced by `is_valid`).
#[cold]
#[inline(never)]
fn scan_str_requires(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let needle = b"(require \"";
    let mut pos = 0;
    while let Some(rel) = bytes[pos..].windows(needle.len()).position(|w| w == needle) {
        let start = pos + rel + needle.len();
        if let Some(end_rel) = bytes[start..].iter().position(|&b| b == b'"') {
            if let Ok(spec) = std::str::from_utf8(&bytes[start..start + end_rel])
                && !spec.starts_with("rvim/")
            {
                out.push(spec.to_owned());
            }
            pos = start + end_rel + 1;
        } else {
            break;
        }
    }
    out
}

#[cold]
#[inline(never)]
fn scan_file_requires(path: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    scan_str_requires(&text)
}

/// A worker can compile a dependent of this module against its `provide` forms alone
/// ([`steel::steel_vm::engine::Engine::add_compile_stub`]); a module with macros must be applied
/// first.
fn stub_eligible(path: &Path) -> bool {
    fs::read_to_string(path)
        .is_ok_and(|text| !steel::steel_vm::engine::source_mentions_syntax(&text))
}

struct PoolTask {
    snap_gen: usize,
    snap: Arc<steel::steel_vm::engine::CompileWorkerSnapshot>,
    offset: usize,
    src: String,
    /// Unapplied in-batch modules the unit requires, compiled against as stubs.
    stubs: Vec<PathBuf>,
}

struct PoolState {
    queue: std::collections::VecDeque<PoolTask>,
    results: Vec<Option<Option<RelocatableModuleImage>>>,
    alive_workers: usize,
    shutdown: bool,
}

struct WorkerExitGuard {
    shared: Arc<PoolShared>,
}

impl Drop for WorkerExitGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.shared.state.lock() {
            guard.alive_workers = guard.alive_workers.saturating_sub(1);
            self.shared.wake_main.notify_all();
        }
    }
}

fn run_pool_task_guarded(
    shared: &PoolShared,
    offset: usize,
    f: impl FnOnce() -> Option<RelocatableModuleImage>,
) {
    let img = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .ok()
        .flatten();
    if img.is_some() {
        shared.compiled.fetch_add(1, Ordering::Relaxed);
    }
    if let Ok(mut guard) = shared.state.lock() {
        guard.results[offset] = Some(img);
        shared.wake_main.notify_one();
    }
}

struct PoolShared {
    state: Mutex<PoolState>,
    wake_workers: Condvar,
    wake_main: Condvar,
    compiled: AtomicUsize,
}

/// Reusable DAG worker pool initialized once per consecutive `(require "...")` run.
/// Workers pull ready tasks from a shared worklist while the main thread pipelines
/// `apply + run` strictly in `init.scm` order as each slot completes.
struct ParallelCompilePool {
    shared: Arc<PoolShared>,
    handles: Vec<std::thread::JoinHandle<()>>,
}

impl ParallelCompilePool {
    #[cold]
    #[inline(never)]
    fn new(
        workers: usize,
        run_len: usize,
        init_path: PathBuf,
        roots: Vec<PathBuf>,
        initial_snap: Arc<steel::steel_vm::engine::CompileWorkerSnapshot>,
    ) -> Self {
        let shared = Arc::new(PoolShared {
            state: Mutex::new(PoolState {
                queue: std::collections::VecDeque::new(),
                results: (0..run_len).map(|_| None).collect(),
                alive_workers: workers,
                shutdown: false,
            }),
            wake_workers: Condvar::new(),
            wake_main: Condvar::new(),
            compiled: AtomicUsize::new(0),
        });
        let roots_arc = Arc::new(roots);
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let shared_w = Arc::clone(&shared);
            let roots_w = Arc::clone(&roots_arc);
            let init_snap_w = Arc::clone(&initial_snap);
            let init_path_w = init_path.clone();
            THREADS_STARTED.fetch_add(1, Ordering::Relaxed);
            handles.push(std::thread::spawn(move || {
                let _exit_guard = WorkerExitGuard {
                    shared: Arc::clone(&shared_w),
                };
                let mut worker =
                    super::snapshot::create_compile_worker_engine(roots_w, &init_snap_w);
                let mut worker_gen = 1usize;
                let mut cp = worker.capture_worker_checkpoint();
                loop {
                    let task = {
                        let mut guard = shared_w.state.lock().expect("pool lock");
                        while guard.queue.is_empty() && !guard.shutdown {
                            guard = shared_w.wake_workers.wait(guard).expect("pool wait");
                        }
                        if guard.shutdown {
                            return;
                        }
                        guard.queue.pop_front()
                    };
                    if let Some(task) = task {
                        run_pool_task_guarded(&shared_w, task.offset, || {
                            if task.snap_gen != worker_gen {
                                worker.restore_compile_state(&task.snap);
                                cp = worker.capture_worker_checkpoint();
                                worker_gen = task.snap_gen;
                            } else {
                                worker.restore_worker_checkpoint(&cp);
                            }
                            if !task.stubs.iter().all(|p| worker.add_compile_stub(p)) {
                                return None;
                            }
                            worker
                                .compile_and_capture_module_unit(
                                    task.src,
                                    init_path_w.clone(),
                                    false,
                                )
                                .ok()
                                .map(|(_, mod_img)| mod_img)
                        });
                    }
                }
            }));
        }
        Self { shared, handles }
    }

    #[cold]
    #[inline(never)]
    fn submit(
        &self,
        snap_gen: usize,
        snap: Arc<steel::steel_vm::engine::CompileWorkerSnapshot>,
        tasks: Vec<(usize, String, Vec<PathBuf>)>,
    ) {
        let mut guard = self.shared.state.lock().expect("pool lock");
        for (offset, src, stubs) in tasks {
            guard.queue.push_back(PoolTask {
                snap_gen,
                snap: Arc::clone(&snap),
                offset,
                src,
                stubs,
            });
        }
        self.shared.wake_workers.notify_all();
    }

    #[cold]
    #[inline(never)]
    fn wait_slot(&self, offset: usize) -> Option<RelocatableModuleImage> {
        let mut guard = self.shared.state.lock().expect("pool lock");
        while guard.results[offset].is_none() && guard.alive_workers > 0 {
            guard = self.shared.wake_main.wait(guard).expect("pool wait");
        }
        guard.results[offset].take().flatten()
    }

    fn compiled_count(&self) -> usize {
        self.shared.compiled.load(Ordering::Relaxed)
    }
}

impl Drop for ParallelCompilePool {
    #[cold]
    #[inline(never)]
    fn drop(&mut self) {
        {
            let mut guard = self.shared.state.lock().expect("pool lock");
            guard.shutdown = true;
            self.shared.wake_workers.notify_all();
        }
        for h in self.handles.drain(..) {
            let _ = h.join();
        }
    }
}

/// Load the pre-compiled `rvim.image` hot section directly onto a fresh engine (deferring
/// its cold section lazily), binding `rvim/%builtin-plugins-register!` and
/// `rvim/%builtin-ftplugins-register!` without compiling any `.scm` source.
#[cold]
#[inline(never)]
pub(super) fn try_apply_runtime_hot_image(engine: &mut steel::steel_vm::engine::Engine) -> bool {
    let Some(window) = ImageWindow::shipped("rvim.image") else {
        return false;
    };
    let Some((rt_hot, rt_cold_loader)) = read_image_inner(window, runtime_image_key(), false)
    else {
        return false;
    };
    if !engine.prepare_startup_hot_image(&rt_hot) {
        return false;
    }
    crate::startup::trace_steel_startup(c"Steel runtime image hit");
    engine
        .run_prepared_startup_hot_image(rt_hot, Some(rt_cold_loader))
        .is_ok()
}

pub(super) fn eval(path: &Path, source: String) -> Result<(), SteelErr> {
    if let Some(dump_path) = std::env::var_os("REOVIM_STEEL_DUMP_RUNTIME_IMAGE") {
        let dump_path = PathBuf::from(dump_path);
        let rt_key = runtime_image_key();
        return runtime::with_engine(|engine| {
            runtime::caught("Steel runtime image dump", || {
                let program = engine.compile_startup_program(source, path.to_path_buf())?;
                engine.run_compiled_startup_ref(&program)?;
                let (hot, cold) = engine.encode_startup_program_split(&program)?;
                let image = portable_startup_image_split(&hot, &cold)?;
                write_image(
                    &dump_path,
                    rt_key,
                    &image.hot,
                    &image.cold,
                    "",
                    &image.files,
                )
                .map_err(|err| {
                    SteelErr::new(
                        steel::rerrs::ErrorKind::Generic,
                        format!("runtime image write: {err}"),
                    )
                })
            })
        });
    }
    let uses_rvim_modules = source.contains("\"rvim/") || source.len() > 1024;
    let source = with_builtin_plugins(source);
    let (Some(dir), Some(key)) = (steel_cache_dir(), cache_key(path, &source)) else {
        return runtime::eval(&source, Some(path)).map(drop);
    };
    let cache = cache_gc::slot_path(&dir, "init", key);
    ACTIVE_INIT_KEY.set(Some(key));
    // Init and module images name the runtime's files under the portable root.
    super::snapshot::set_portable_root();
    let image = read_image(&cache, key);
    let rt_image = if image.is_none() && uses_rvim_modules {
        ImageWindow::shipped("rvim.image")
            .and_then(|window| read_image_inner(window, runtime_image_key(), false))
    } else {
        None
    };
    let mods_dir = Some(dir.join("mods"));
    let mod_cache_enabled =
        std::env::var_os("REOVIM_STEEL_MOD_CACHE").as_deref() != Some(OsStr::new("0"));
    runtime::with_engine(|engine| {
        runtime::caught("Steel startup evaluation", || {
            if let Some((mut hot, cold_loader)) = image {
                if engine.prepare_startup_hot_image(&hot) {
                    crate::startup::trace_steel_startup(c"Steel init image hit");
                    let sourced = hot.take_sourced_files();
                    STARTUP_SOURCED_REPLAY.with(|cell| *cell.borrow_mut() = sourced);
                    let _replay_guard = ReplayGuard;
                    return engine
                        .run_prepared_startup_hot_image(hot, Some(cold_loader))
                        .map(drop);
                }
                trace_cache_skip(&"symbol map base mismatch");
            }
            let result = eval_cold_miss(
                engine,
                path,
                source,
                cache,
                key,
                rt_image,
                mods_dir,
                mod_cache_enabled,
            );
            dump_cold_stats();
            result
        })
    })
}

/// At or below this many CPUs Steel startup starts no threads before the first screen: a
/// thread only takes the core from the main thread.
const SERIAL_MAX_CPUS: usize = 2;

/// `:source` of a file holding only top-level requires after startup (a config's deferred
/// modules): load each module from its `mods/` image, as startup does, and compile and write
/// the image on a miss. `None` leaves the file to the plain evaluation path: a file with other
/// forms, a running Steel builtin (the engine is borrowed), or no cache directory.
pub(super) fn eval_post_startup_requires(
    path: &Path,
    source: &str,
) -> Option<Result<(), SteelErr>> {
    if runtime::depth() != 0
        || std::env::var_os("REOVIM_STEEL_MOD_CACHE").as_deref() == Some(OsStr::new("0"))
    {
        return None;
    }
    let units = split_top_level_forms(source)?;
    if !units
        .iter()
        .all(|u| matches!(u, TopLevelUnit::Require { .. }))
    {
        return None;
    }
    let mods_dir = steel_cache_dir()?.join("mods");
    // SAFETY: Startup has initialized runtimepath and this runs on the editor thread.
    let roots = unsafe { crate::runtime::steel_loader::runtimepath_roots() };
    let mut written: Vec<(PathBuf, [u8; 16], RelocatableModuleImage)> = Vec::new();
    let result = runtime::with_engine(|engine| {
        runtime::caught("Steel evaluation", || {
            // Startup's modules, so a module it loaded is not loaded again.
            engine.ensure_cold_startup_loaded();
            let mut deferred = DeferredColdState::default();
            let mut resolve_memo = ResolveMemo::default();
            let result = (|| {
                for unit in &units {
                    let TopLevelUnit::Require { spec, src } = unit else {
                        unreachable!();
                    };
                    let fresh =
                        resolve_require_in_roots(roots.as_deref(), path, spec).filter(|c| {
                            !engine.module_is_loaded(c) && !deferred.by_path.contains_key(c)
                        });
                    let hit = fresh.as_ref().and_then(|canonical| {
                        let mkey = mod_cache_key(canonical);
                        let read = read_mod_hot(&mod_cache_path(&mods_dir, mkey), mkey)?;
                        let valid = read.hot.is_valid(
                            engine,
                            read.mtime,
                            &deferred.providers,
                            &mut |req| {
                                resolve_memo.resolve(roots.as_deref(), &req.requester, &req.spec)
                            },
                        );
                        valid.then_some(read)
                    });
                    if let (Some(canonical), Some(read)) = (fresh.as_ref(), hit)
                        && let Ok(prog) = engine.apply_relocatable_module_hot(&read.hot, false)
                    {
                        deferred.run_unit(engine, &prog)?;
                        deferred.record(canonical, &read.hot, read.cold_ref);
                        continue;
                    }
                    // Compiling needs the full state of the modules applied so far.
                    deferred.flush_all(engine);
                    runtime::count_eval();
                    let Some(canonical) = fresh else {
                        engine.compile_and_run_raw_program_with_path(
                            src.clone(),
                            path.to_path_buf(),
                        )?;
                        continue;
                    };
                    let (prog, mod_img) = engine.compile_and_capture_module_unit(
                        src.clone(),
                        path.to_path_buf(),
                        false,
                    )?;
                    engine.run_compiled_startup_ref(&prog)?;
                    let mkey = mod_cache_key(&canonical);
                    written.push((mod_cache_path(&mods_dir, mkey), mkey, mod_img));
                }
                Ok(())
            })();
            // Before the cold sections are armed: setting the text loads whatever is pending.
            engine.set_source_text(path.to_path_buf(), source.to_owned());
            let remaining = deferred.remaining_refs();
            if !remaining.is_empty() {
                engine.set_pending_cold_mods(Some(Arc::new(move |compiler| {
                    for r in &remaining {
                        if let Some(mc) = read_mod_cold(r) {
                            compiler.apply_module_cold(&mc);
                        }
                    }
                })));
            }
            result
        })
    });
    for (mpath, mkey, mod_img) in written {
        if let Ok((hot, cold)) = mod_img.to_split_bytes()
            && (MOD_HEADER_LEN + hot.len() + cold.len()) as u64 <= MAX_MOD_BYTES
        {
            let _ = write_mod_image(&mpath, mkey, &hot, &cold);
        }
    }
    Some(result)
}

pub(super) fn available_cpus() -> usize {
    // Internal test-only hook (not a user knob): single-core tests on many-core hosts.
    if let Some(n) = std::env::var("RVI_STEEL_TEST_CPUS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
    {
        return n.max(1);
    }
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// Worker engines for a cold start's parallel module compile on `cpus` CPUs; 0 compiles on
/// the main thread, since on one or two CPUs workers only take cores from it.
fn cold_compile_workers(cpus: usize) -> usize {
    if cpus <= SERIAL_MAX_CPUS {
        0
    } else {
        cpus.saturating_sub(2).clamp(2, 8)
    }
}

static PAR_IMAGES_REJECTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn dump_cold_stats() {
    if let Some(path) = std::env::var_os("RVI_STEEL_COLD_STATS_PATH")
        && !path.is_empty()
    {
        let copied = steel::compiler::compiler::lifted_shadow_names_copied();
        let checks = steel::steel_vm::engine::module_image_file_checks();
        let rejected = PAR_IMAGES_REJECTED.load(std::sync::atomic::Ordering::Relaxed);
        let tree_copies = steel::parser::expander::expansion_tree_copies();
        let hashes = steel::steel_vm::engine::symbol_map_hashes();
        let threads = THREADS_STARTED.load(Ordering::Relaxed);
        let _ = std::fs::write(
            path,
            format!(
                "{{\"shadow_names_copied\":{copied},\"module_image_file_checks\":{checks},\"par_images_rejected\":{rejected},\"expansion_tree_copies\":{tree_copies},\"symbol_map_hashes\":{hashes},\"threads_started\":{threads}}}\n"
            ),
        );
    }
}

#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn eval_cold_miss(
    engine: &mut steel::steel_vm::engine::Engine,
    path: &Path,
    source: String,
    cache: PathBuf,
    key: [u8; 16],
    rt_image: Option<(StartupHotImage, PendingColdLoader)>,
    mods_dir: Option<PathBuf>,
    mod_cache_enabled: bool,
) -> Result<(), SteelErr> {
    let rt_base = if let Some((rt_hot, rt_cold_loader)) = rt_image {
        if engine.prepare_startup_hot_image(&rt_hot) {
            if let Ok(rt_cold) = rt_cold_loader() {
                crate::startup::trace_steel_startup(c"Steel runtime image hit");
                engine.apply_runtime_base_image(rt_hot, rt_cold).ok()
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    STARTUP_SOURCED_RECORD.with(|cell| *cell.borrow_mut() = Some((Vec::new(), Vec::new())));
    let _record_guard = RecordGuard;

    let split_units = if mod_cache_enabled && mods_dir.is_some() {
        split_top_level_forms(&source).filter(|units| {
            units
                .iter()
                .filter(|u| matches!(u, TopLevelUnit::Require { .. }))
                .count()
                >= 2
        })
    } else {
        None
    };

    let parallel_enabled = std::env::var_os("REOVIM_STEEL_COLD_PARALLEL").as_deref()
        != Some(OsStr::new("0"))
        && (std::env::var_os("RVI_STEEL_COLD_WORKERS").is_some()
            || cold_compile_workers(available_cpus()) > 0);
    let mut pending_mods: Vec<(PathBuf, [u8; 16], RelocatableModuleImage)> = Vec::new();
    let mut deferred = DeferredColdState::default();
    let program = if let (Some(units), Some(mods_dir)) = (split_units, mods_dir) {
        let mut combined: Option<StartupProgram> = None;
        let mut hits = 0usize;
        let mut misses = 0usize;
        let mut par_workers = 0usize;
        let mut par_pool_inits = 0usize;
        let mut par_waves = 0usize;
        let mut par_compiled = 0usize;
        let mut par_applied = 0usize;
        // SAFETY: Startup has initialized runtimepath and this runs on the editor thread.
        let mut roots = unsafe { crate::runtime::steel_loader::runtimepath_roots() };
        // Cleared whenever an inline form may have changed `runtimepath`.
        let mut resolve_memo = ResolveMemo::default();
        let mut ui = 0usize;
        while ui < units.len() {
            if let TopLevelUnit::Inline(src) = &units[ui] {
                deferred.flush_for_inline(src, path, roots.as_deref(), engine);
                let first = combined.is_none();
                let prog = match engine.compile_startup_unit(src.clone(), path.to_path_buf(), first)
                {
                    Ok(p) => p,
                    Err(err) => {
                        if deferred.flush_all(engine) {
                            engine.compile_startup_unit(src.clone(), path.to_path_buf(), first)?
                        } else {
                            return Err(err);
                        }
                    }
                };
                deferred.run_unit(engine, &prog)?;
                // Inline expressions may update `runtimepath` (e.g. `opt-prepend`).
                // SAFETY: Editor thread with initialized runtimepath.
                roots = unsafe { crate::runtime::steel_loader::runtimepath_roots() };
                resolve_memo = ResolveMemo::default();
                match &mut combined {
                    Some(acc) => acc.append(prog),
                    None => combined = Some(prog),
                }
                ui += 1;
                continue;
            }

            // Collect a consecutive run of top-level `(require "...")` units.
            let run_start = ui;
            while ui < units.len() && matches!(units[ui], TopLevelUnit::Require { .. }) {
                ui += 1;
            }
            let run_len = ui - run_start;
            let mut resolved: Vec<Option<PathBuf>> = Vec::with_capacity(run_len);
            let mut uncached_count = 0usize;
            let mut has_mod: Vec<bool> = Vec::with_capacity(run_len);
            let mut file_sizes: Vec<u64> = Vec::with_capacity(run_len);
            let mut cached_to_decode: Vec<(usize, PathBuf, [u8; 16])> = Vec::new();
            for offset in 0..run_len {
                let TopLevelUnit::Require { spec, .. } = &units[run_start + offset] else {
                    unreachable!();
                };
                let res = resolve_require_in_roots(roots.as_deref(), path, spec);
                let mut found_mod = false;
                if let Some(c) = res.as_ref() {
                    let mkey = mod_cache_key(c);
                    let mpath = mod_cache_path(&mods_dir, mkey);
                    if mpath.is_file() {
                        found_mod = true;
                        cached_to_decode.push((offset, mpath, mkey));
                    }
                }
                if !found_mod {
                    uncached_count += 1;
                }
                has_mod.push(found_mod);
                file_sizes.push(
                    res.as_ref()
                        .and_then(|p| fs::metadata(p).ok())
                        .map_or(0, |m| m.len()),
                );
                resolved.push(res);
            }
            let mut predecoded_hots = decode_mod_hots(&cached_to_decode, run_len);
            let mut max_dep: Vec<Option<usize>> = vec![None; run_len];
            let mut dep_fanout: Vec<usize> = vec![0; run_len];
            // `(provider unit, module)`: a module required from an earlier unit that is not
            // waited for; until that unit is applied, a worker compiles against a stub of it.
            let mut stub_deps: Vec<Vec<(usize, PathBuf)>> = vec![Vec::new(); run_len];
            if parallel_enabled
                && uncached_count >= 3
                && let Some(roots_slice) = roots.as_deref()
            {
                let batch_paths: HashMap<PathBuf, usize> = resolved
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, p)| p.clone().map(|pb| (pb, idx)))
                    .collect();
                let mut ext_counts: HashMap<PathBuf, (String, usize)> = HashMap::new();
                let mut scanned_requires: HashMap<PathBuf, Vec<(String, PathBuf)>> = HashMap::new();
                let mut first_forward_loader: HashMap<usize, usize> = HashMap::new();
                let mut stub_ok: HashMap<PathBuf, bool> = HashMap::new();
                for (idx, maybe_path) in resolved.iter().enumerate() {
                    let Some(mod_file) = maybe_path else {
                        continue;
                    };
                    let mut seen_local = std::collections::HashSet::new();
                    let mut stack = vec![mod_file.clone()];
                    let mut seen_providers = std::collections::HashSet::new();
                    let mut seen_stub_providers = std::collections::HashSet::new();
                    while let Some(cur) = stack.pop() {
                        let edges = scanned_requires.entry(cur.clone()).or_insert_with(|| {
                            scan_file_requires(&cur)
                                .into_iter()
                                .filter_map(|spec| {
                                    resolve_require_in_roots(Some(roots_slice), &cur, &spec)
                                        .map(|p| (spec, p))
                                })
                                .collect()
                        });
                        for (dep_spec, dep_path) in edges.iter() {
                            if let Some(&provider_idx) = batch_paths.get(dep_path) {
                                // A module an earlier unit already loads is in the engine once
                                // that unit is applied; its own later line adds nothing to wait for.
                                let provider = first_forward_loader
                                    .get(&provider_idx)
                                    .copied()
                                    .unwrap_or(provider_idx);
                                let mut stubbed = || {
                                    *stub_ok
                                        .entry(dep_path.clone())
                                        .or_insert_with(|| stub_eligible(dep_path))
                                };
                                if provider_idx < idx && stubbed() {
                                    if seen_stub_providers.insert(provider) {
                                        dep_fanout[provider] += 1;
                                    }
                                    stub_deps[idx].push((provider, dep_path.clone()));
                                } else if provider_idx < idx && seen_providers.insert(provider) {
                                    dep_fanout[provider] += 1;
                                    max_dep[idx] =
                                        Some(max_dep[idx].map_or(provider, |m| m.max(provider)));
                                } else if provider_idx > idx {
                                    // This unit loads a later unit's module itself. Compiling
                                    // the later unit before this one is applied would build
                                    // that module twice and reject the second image.
                                    max_dep[provider_idx] =
                                        Some(max_dep[provider_idx].map_or(idx, |m| m.max(idx)));
                                    // Only the first unit that loads it builds it: every later
                                    // one waits for that unit, or its worker image would define
                                    // the module again and be rejected.
                                    let first =
                                        *first_forward_loader.entry(provider_idx).or_insert(idx);
                                    if first < idx && stubbed() {
                                        if seen_stub_providers.insert(first) {
                                            dep_fanout[first] += 1;
                                        }
                                        stub_deps[idx].push((first, dep_path.clone()));
                                    } else if first < idx && seen_providers.insert(first) {
                                        dep_fanout[first] += 1;
                                        max_dep[idx] =
                                            Some(max_dep[idx].map_or(first, |m| m.max(first)));
                                    }
                                }
                            } else if seen_local.insert(dep_path.clone()) {
                                // Count every module a unit reaches, not only its direct
                                // requires: one shared through other modules would otherwise
                                // be built into several worker images, and all but the first
                                // would be rejected and recompiled on this thread. A transitive
                                // spec is relative to its requester, so it is required by path.
                                let spec = if cur == *mod_file {
                                    dep_spec.clone()
                                } else {
                                    dep_path.to_string_lossy().into_owned()
                                };
                                ext_counts
                                    .entry(dep_path.clone())
                                    .and_modify(|e| e.1 += 1)
                                    .or_insert((spec, 1));
                                stack.push(dep_path.clone());
                            }
                        }
                    }
                }
                let mut shared_helpers: Vec<(PathBuf, String)> = ext_counts
                    .into_iter()
                    .filter(|(p, (_, cnt))| {
                        *cnt >= 2
                            && !engine.module_is_loaded(p)
                            && !deferred.providers.contains_key(p)
                    })
                    .map(|(p, (spec, _))| (p, spec))
                    .collect();
                for i in 1..shared_helpers.len() {
                    let mut j = i;
                    while j > 0 && shared_helpers[j].0 < shared_helpers[j - 1].0 {
                        shared_helpers.swap(j, j - 1);
                        j -= 1;
                    }
                }
                let mut compiled_helpers = Vec::with_capacity(shared_helpers.len());
                for (helper_path, helper_spec) in shared_helpers {
                    let helper_src = format!("(require \"{helper_spec}\")");
                    let mkey = helper_cache_key(&helper_path);
                    let mpath = mod_cache_path(&mods_dir, mkey);
                    if let Ok((prog, mod_img)) = engine.compile_and_capture_module_unit(
                        helper_src,
                        path.to_path_buf(),
                        combined.is_none(),
                    ) {
                        deferred.run_unit(engine, &prog)?;
                        pending_mods.push((mpath, mkey, mod_img));
                        match &mut combined {
                            Some(acc) => acc.append(prog),
                            None => combined = Some(prog),
                        }
                        compiled_helpers.push(helper_path);
                    }
                }
                write_helper_list(
                    &helper_list_path(&mods_dir, path, run_start),
                    &compiled_helpers,
                );
            } else if !parallel_enabled {
                // Units compiled on this thread define the helpers they load themselves.
                let _ = fs::remove_file(helper_list_path(&mods_dir, path, run_start));
            } else {
                // The units' cached images were compiled with the shared helpers loaded, and no
                // unit image defines them. Apply the helpers' own images at the point the cold
                // start ran them, or the first unit importing one finds it missing and recompiles.
                for helper_path in read_helper_list(&helper_list_path(&mods_dir, path, run_start)) {
                    let mkey = helper_cache_key(&helper_path);
                    let Some(ModHotRead {
                        hot,
                        mtime,
                        cold_ref,
                    }) = read_mod_hot(&mod_cache_path(&mods_dir, mkey), mkey)
                    else {
                        continue;
                    };
                    let valid = hot.is_valid(engine, mtime, &deferred.providers, &mut |req| {
                        resolve_memo.resolve(roots.as_deref(), &req.requester, &req.spec)
                    });
                    if !valid {
                        continue;
                    }
                    let Ok(prog) = engine.apply_relocatable_module_hot(&hot, combined.is_none())
                    else {
                        continue;
                    };
                    deferred.run_unit(engine, &prog)?;
                    deferred.record(&helper_path, &hot, cold_ref);
                    match &mut combined {
                        Some(acc) => acc.append(prog),
                        None => combined = Some(prog),
                    }
                }
            }

            // A cached unit whose files changed (the edited one on an edit start) is compiled
            // again. Found by its stat check before any unit is applied, it compiles on a worker
            // while the units before it are applied and run. Its old image names the modules it
            // imports; the earlier unit defining each is stubbed or, with macros, waited for.
            let mut stale: Vec<usize> = Vec::new();
            for (offset, read) in predecoded_hots.iter().enumerate() {
                if let Some(read) = read
                    && !read.hot.files_unchanged(read.mtime, &mut |req| {
                        resolve_memo.resolve(roots.as_deref(), &req.requester, &req.spec)
                    })
                {
                    stale.push(offset);
                }
            }
            let stale_early =
                parallel_enabled && uncached_count < 3 && !stale.is_empty() && roots.is_some();
            if stale_early {
                let defines: Vec<Vec<PathBuf>> = predecoded_hots
                    .iter()
                    .map(|read| {
                        read.as_ref().map_or_else(Vec::new, |r| {
                            r.hot
                                .defined_modules()
                                .iter()
                                .map(|(p, _)| p.clone())
                                .collect()
                        })
                    })
                    .collect();
                for &idx in &stale {
                    let Some(read) = predecoded_hots[idx].as_ref() else {
                        continue;
                    };
                    for (module, _) in read.hot.imported_providers() {
                        let Some(provider) = (0..idx).find(|&j| defines[j].contains(module)) else {
                            continue;
                        };
                        if !stale.contains(&provider) && stub_eligible(module) {
                            stub_deps[idx].push((provider, module.clone()));
                        } else {
                            max_dep[idx] = Some(max_dep[idx].map_or(provider, |m| m.max(provider)));
                        }
                    }
                    has_mod[idx] = false;
                }
            }
            for &idx in &stale {
                predecoded_hots[idx] = None;
            }

            let mut pool: Option<ParallelCompilePool> = None;
            let mut submitted: Vec<bool> = vec![false; run_len];
            let mut snap_gen = 0usize;
            for offset in 0..run_len {
                // Dispatch all uncached modules whose in-batch dependencies have already been
                // applied (`max_dep < offset`), prioritizing providers & heavy modules (LPT)
                // while keeping early modules fed for main-thread pipelined apply+run.
                if (stale_early || parallel_enabled && uncached_count >= 3)
                    && let Some(roots_slice) = roots.as_deref()
                {
                    let mut ready: Vec<usize> = (offset..run_len)
                        .filter(|&idx| {
                            !submitted[idx]
                                && !has_mod[idx]
                                && max_dep[idx].is_none_or(|d| d < offset)
                        })
                        .collect();
                    let worth_parallel = ready.len() >= 2
                        || (pool.is_some() && ready.len() == 1 && ready[0] > offset)
                        || (stale_early && ready.iter().any(|&idx| idx > offset));
                    if worth_parallel {
                        // Sort ready queue: (is_provider || >=20KB) first by size DESC,
                        // then smaller non-provider modules by original offset ASC so the
                        // main thread can pipeline apply+run immediately while heavy modules compile.
                        let prio = |idx: usize| -> (bool, u64, usize) {
                            let heavy_or_prov = dep_fanout[idx] > 0 || file_sizes[idx] >= 20_480;
                            (
                                heavy_or_prov,
                                if heavy_or_prov { file_sizes[idx] } else { 0 },
                                usize::MAX - idx,
                            )
                        };
                        for i in 1..ready.len() {
                            let mut j = i;
                            while j > 0 && prio(ready[j]) > prio(ready[j - 1]) {
                                ready.swap(j, j - 1);
                                j -= 1;
                            }
                        }
                        deferred.flush_all(engine);
                        let snap = Arc::new(engine.snapshot_compile_state());
                        snap_gen += 1;
                        par_waves += 1;
                        if pool.is_none() {
                            // Internal test-only hook (not a user knob) for 2/4-core determinism tests.
                            let max_w = std::env::var("RVI_STEEL_COLD_WORKERS")
                                .ok()
                                .and_then(|s| s.parse::<usize>().ok())
                                .map(|n| n.clamp(1, 8))
                                .unwrap_or_else(|| cold_compile_workers(available_cpus()));
                            let w = if stale_early {
                                stale.len()
                            } else {
                                uncached_count
                            }
                            .min(max_w);
                            par_workers = par_workers.max(w);
                            par_pool_inits += w;
                            pool = Some(ParallelCompilePool::new(
                                w,
                                run_len,
                                path.to_path_buf(),
                                roots_slice.to_vec(),
                                Arc::clone(&snap),
                            ));
                        }
                        let tasks: Vec<(usize, String, Vec<PathBuf>)> = ready
                            .iter()
                            .map(|&idx| {
                                submitted[idx] = true;
                                let TopLevelUnit::Require { src, .. } = &units[run_start + idx]
                                else {
                                    unreachable!();
                                };
                                let stubs = stub_deps[idx]
                                    .iter()
                                    .filter(|(provider, _)| *provider >= offset)
                                    .map(|(_, module)| module.clone())
                                    .collect();
                                (idx, src.clone(), stubs)
                            })
                            .collect();
                        pool.as_ref()
                            .expect("pool initialized")
                            .submit(snap_gen, snap, tasks);
                    }
                }

                let TopLevelUnit::Require { src, .. } = &units[run_start + offset] else {
                    unreachable!();
                };
                let resolved_mod = &resolved[offset];
                let par_img = if submitted[offset] {
                    pool.as_ref().expect("pool initialized").wait_slot(offset)
                } else {
                    None
                };
                let had_par_img = par_img.is_some();
                let unit_prog = if let Some(mod_img) = par_img
                    && mod_img.fits_engine(engine, &deferred.providers)
                    && let Ok(prog) =
                        engine.apply_relocatable_module_image(&mod_img, combined.is_none())
                {
                    misses += 1;
                    par_applied += 1;
                    deferred.run_unit(engine, &prog)?;
                    if let Some(canonical) = resolved_mod {
                        let mkey = mod_cache_key(canonical);
                        let mpath = mod_cache_path(&mods_dir, mkey);
                        pending_mods.push((mpath, mkey, mod_img));
                    }
                    prog
                } else {
                    if had_par_img {
                        PAR_IMAGES_REJECTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    let cached_hit = resolved_mod.as_ref().and_then(|canonical| {
                        let ModHotRead {
                            hot,
                            mtime: _,
                            cold_ref,
                        } = predecoded_hots[offset].take()?;
                        // Its files were checked above; a stale unit's image was dropped there.
                        if !hot.fits_engine(engine, &deferred.providers) {
                            return None;
                        }
                        let prog = engine
                            .apply_relocatable_module_hot(&hot, combined.is_none())
                            .ok()?;
                        Some((canonical, hot, cold_ref, prog))
                    });
                    if let Some((canonical, hot, cold_ref, prog)) = cached_hit {
                        hits += 1;
                        deferred.run_unit(engine, &prog)?;
                        deferred.record(canonical, &hot, cold_ref);
                        prog
                    } else {
                        misses += 1;
                        if let Some(canonical) = resolved_mod {
                            deferred.flush_transitive_deps(canonical, roots.as_deref(), engine);
                        }
                        let (prog, mod_img) = match engine.compile_and_capture_module_unit(
                            src.clone(),
                            path.to_path_buf(),
                            combined.is_none(),
                        ) {
                            Ok(res) => res,
                            Err(err) => {
                                if deferred.flush_all(engine) {
                                    engine.compile_and_capture_module_unit(
                                        src.clone(),
                                        path.to_path_buf(),
                                        combined.is_none(),
                                    )?
                                } else {
                                    return Err(err);
                                }
                            }
                        };
                        deferred.run_unit(engine, &prog)?;
                        if let Some(canonical) = resolved_mod {
                            let mkey = mod_cache_key(canonical);
                            let mpath = mod_cache_path(&mods_dir, mkey);
                            pending_mods.push((mpath, mkey, mod_img));
                        }
                        prog
                    }
                };
                match &mut combined {
                    Some(acc) => acc.append(unit_prog),
                    None => combined = Some(unit_prog),
                }
            }
            if let Some(pool) = pool {
                par_compiled += pool.compiled_count();
            }
        }
        if par_workers > 0
            && let Ok(msg) = CString::new(format!(
                "Steel init parallel (workers={par_workers}, pool_inits={par_pool_inits}, compiled={par_compiled}, applied={par_applied})"
            ))
        {
            crate::startup::trace_steel_startup(&msg);
        }
        if par_workers > 0
            && let Ok(msg) = CString::new(format!("Steel init dispatch (waves={par_waves})"))
        {
            crate::startup::trace_steel_startup(&msg);
        }
        if let Ok(msg) = CString::new(format!(
            "Steel init incremental (hits={hits}, misses={misses})"
        )) {
            crate::startup::trace_steel_startup(&msg);
        }
        engine.set_source_text(path.to_path_buf(), source);
        combined.expect("split_units had at least 2 require units")
    } else {
        crate::startup::trace_steel_startup(c"Steel init compile");
        let program = engine.compile_startup_program(source, path.to_path_buf())?;
        engine.run_compiled_startup_ref(&program)?;
        program
    };

    let (sourced_files, extra_requires) = STARTUP_SOURCED_RECORD
        .with(|cell| cell.borrow_mut().take())
        .unwrap_or_default();
    let encoded = cache_writable().then(|| {
        engine.encode_startup_program_hot_and_cold(
            &program,
            sourced_files,
            &extra_requires,
            rt_base.as_ref(),
            &deferred.dep_hashes,
            &deferred.dep_stats,
        )
    });
    let remaining_cold_refs = deferred.remaining_refs();
    let bg_cold_refs = remaining_cold_refs.clone();
    if !remaining_cold_refs.is_empty() {
        engine.set_pending_cold_mods(Some(Arc::new(move |compiler| {
            for r in &remaining_cold_refs {
                if let Some(mc) = read_mod_cold(r) {
                    compiler.apply_module_cold(&mc);
                }
            }
        })));
    }
    match encoded {
        Some(Ok((hot, mut cold))) => {
            // Offload StartupColdImage bincode serialization (~40 ms), xxh3 hashing,
            // disk write, atomic rename, and per-module `.mod` writes to a background
            // thread so startup reaches `--- NVIM STARTED ---` immediately;
            // `flush_pending_write()` joins cleanly during `os_exit` / `shutdown()`.
            flush_pending_write();
            crate::startup::trace_steel_startup(c"Steel init image bg-encode");
            let cache_bg = cache.clone();
            let write: Box<dyn FnOnce() + Send> = Box::new(move || {
                for r in &bg_cold_refs {
                    if let Some(mc) = read_mod_cold(r) {
                        cold.merge_module_cold(mc);
                    }
                }
                let files = cold.take_dependency_files();
                if let Ok(cold_bytes) = cold.encode_bytes()
                    && HEADER_LEN + (hot.len() as u64) + (cold_bytes.len() as u64)
                        <= MAX_IMAGE_BYTES
                {
                    let root = portable_root().unwrap_or("");
                    let _ = write_image(&cache_bg, key, &hot, &cold_bytes, root, &files);
                }
                for (mpath, mkey, mod_img) in pending_mods {
                    if let Ok((mhot, mcold)) = mod_img.to_split_bytes()
                        && (MOD_HEADER_LEN + mhot.len() + mcold.len()) as u64 <= MAX_MOD_BYTES
                    {
                        let _ = write_mod_image(&mpath, mkey, &mhot, &mcold);
                    }
                }
                if let Some(dir) = cache_bg.parent() {
                    cache_gc::evict_slots(dir, "init");
                    cache_gc::prune_mods(&dir.join("mods"));
                }
            });
            if available_cpus() <= SERIAL_MAX_CPUS {
                PENDING_IMAGE_WRITE
                    .with(|cell| *cell.borrow_mut() = Some(PendingImageWrite::Queued(write)));
                let _ = crate::runtime_rs::uv::schedule(start_queued_write);
            } else {
                spawn_image_write(write);
            }
        }
        Some(Err(err)) => trace_cache_skip(&err),
        None => trace_cache_skip(&"cache dir not writable"),
    }
    Ok(())
}

#[cold]
#[inline(never)]
fn trace_cache_skip(reason: &dyn std::fmt::Display) {
    if let Ok(message) = CString::new(format!("Steel init image skipped: {reason}")) {
        crate::startup::trace_steel_startup(&message);
    }
}

#[cfg(test)]
mod cold_worker_tests {
    use super::cold_compile_workers;

    /// On one or two CPUs, worker engines only fight the main thread for the same cores
    /// (Linux 1 CPU: 704 ms for 31 modules with 2 workers): a cold start compiles serially.
    #[test]
    fn cold_compile_is_serial_on_two_cpus_or_fewer() {
        assert_eq!(cold_compile_workers(1), 0);
        assert_eq!(cold_compile_workers(2), 0);
        for cpus in 3..=64 {
            let workers = cold_compile_workers(cpus);
            assert!(
                (1..=8).contains(&workers),
                "{cpus} CPUs -> {workers} workers"
            );
            assert!(workers < cpus, "{cpus} CPUs -> {workers} workers");
        }
    }
}

#[cfg(test)]
mod bytecode_dump_tests {
    use super::*;
    use steel::compiler::modules::SourceModuleResolver;

    struct RootsResolver(Vec<PathBuf>);

    impl SourceModuleResolver for RootsResolver {
        fn resolve(&self, _name: &str) -> Option<String> {
            None
        }

        fn exists(&self, _name: &str) -> bool {
            false
        }

        fn resolve_path(&self, name: &str) -> Option<PathBuf> {
            crate::runtime::steel_loader::resolve_module_in_roots(&self.0, name)
        }
    }

    #[test]
    fn base_hash_mismatch_falls_back_cleanly_and_rewrites_image() {
        let dir =
            std::env::temp_dir().join(format!("rvi-b52-base-mismatch-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let init_path = dir.join("init.scm");
        let cache_file = dir.join("init.image");
        let src = "(define b52-fallback-ok 42)\nb52-fallback-ok\n";
        fs::write(&init_path, src).expect("write init.scm");
        let key = cache_key(&init_path, src).expect("cache key");

        let mut writer = super::super::snapshot::create_engine().expect("writer engine");
        let program = writer
            .compile_startup_program(src.to_owned(), init_path.clone())
            .expect("compile");
        let (mut hot, cold) = writer
            .encode_startup_program_split(&program)
            .expect("encode split");
        // Corrupt 1 bit of `symbol_map_base_hash` (first 16 bytes right after meta_len + hot symbol table)
        // while keeping MAGIC, key, hot_xxh3, and cold_xxh3 completely valid.
        let sym_len = u32::from_le_bytes(hot[4..8].try_into().unwrap()) as usize;
        hot[8 + sym_len] ^= 0xff;
        write_image(&cache_file, key, &hot, &cold, "", &[]).expect("write tampered image");

        // Reader sees a valid RVISCM8 image (magic/key/xxh3 all pass), detects base mismatch
        // BEFORE mutating engine state, and falls back to fresh compile + overwrite.
        let (tampered_hot, _) = read_image(&cache_file, key).expect("tampered image passes xxh3");
        let mut reader = super::super::snapshot::create_engine().expect("reader engine");
        assert!(
            !reader.prepare_startup_hot_image(&tampered_hot),
            "tampered base hash must be rejected before run_prepared_startup_hot_image"
        );
        let fresh = reader
            .compile_startup_program(src.to_owned(), init_path.clone())
            .expect("fresh compile after base mismatch");
        let (fresh_hot, fresh_cold) = reader
            .encode_startup_program_split(&fresh)
            .expect("fresh encode split");
        let vals = reader.run_compiled_startup(fresh).expect("run fresh");
        assert_eq!(vals.last().map(ToString::to_string).as_deref(), Some("42"));
        write_image(&cache_file, key, &fresh_hot, &fresh_cold, "", &[]).expect("overwrite image");

        // Rewritten image now matches a fresh engine cleanly.
        let (reloaded_hot, reloaded_cold) = read_image(&cache_file, key).expect("reloaded image");
        let mut reader2 = super::super::snapshot::create_engine().expect("reader2 engine");
        assert!(reader2.prepare_startup_hot_image(&reloaded_hot));
        let vals2 = reader2
            .run_prepared_startup_hot_image(reloaded_hot, Some(reloaded_cold))
            .expect("run reloaded");
        assert_eq!(vals2.last().map(ToString::to_string).as_deref(), Some("42"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_subpath_never_returns_unexpanded_tilde() {
        assert_eq!(absolute_or_none(PathBuf::from("~/x")), None);
        assert_eq!(
            absolute_or_none(PathBuf::from("~/.cache/rvim/steel/prelude.image")),
            None
        );
        assert_eq!(absolute_or_none(PathBuf::from("relative/path")), None);
        assert_eq!(
            absolute_or_none(PathBuf::from("/x")),
            Some(PathBuf::from("/x"))
        );
    }

    #[test]
    fn mmap_split_image_cold_loader_is_idempotent_and_survives_file_unlink() {
        let dir =
            std::env::temp_dir().join(format!("rvi-b3-mmap-idempotent-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let init_path = dir.join("init.scm");
        let cache_file = dir.join("init.image");
        let src = "(define b3-val 99)\n(define (b3-add x) (+ b3-val x))\nb3-val\n";
        fs::write(&init_path, src).expect("write init.scm");
        let key = cache_key(&init_path, src).expect("cache key");

        let mut writer = super::super::snapshot::create_engine().expect("writer engine");
        let program = writer
            .compile_startup_program(src.to_owned(), init_path.clone())
            .expect("compile");
        let (hot_bytes, cold_bytes) = writer
            .encode_startup_program_split(&program)
            .expect("encode split");
        write_image(&cache_file, key, &hot_bytes, &cold_bytes, "", &[]).expect("write image");

        let (hot, cold_loader) = read_image(&cache_file, key).expect("mmap read_image");

        // Unlinking the on-disk file after mmap must not invalidate the mapping or cold loader.
        fs::remove_file(&cache_file).expect("unlink cache_file");

        // Cold loader must be idempotent (re-callable across A4 drop/re-arm cycles).
        let cold1 = cold_loader().expect("first cold load");
        let cold2 = cold_loader().expect("second cold load");
        drop(cold1);
        drop(cold2);

        // Hot execution + subsequent dynamic eval (triggering cold load) must work cleanly.
        let mut reader = super::super::snapshot::create_engine().expect("reader engine");
        assert!(reader.prepare_startup_hot_image(&hot));
        let vals = reader
            .run_prepared_startup_hot_image(hot, Some(cold_loader))
            .expect("run hot");
        assert_eq!(vals.last().map(ToString::to_string).as_deref(), Some("99"));

        let eval_vals = reader
            .compile_and_run_raw_program("(b3-add 1)")
            .expect("dynamic eval triggers cold load");
        assert_eq!(
            eval_vals.last().map(ToString::to_string).as_deref(),
            Some("100")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mmap_cold_loader_handles_inplace_truncate_without_sigbus() {
        let dir = std::env::temp_dir().join(format!("rvi-b3-mmap-truncate-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let init_path = dir.join("init.scm");
        let cache_file = dir.join("init.image");
        let src = "(define b3-trunc 7)\nb3-trunc\n";
        fs::write(&init_path, src).expect("write init.scm");
        let key = cache_key(&init_path, src).expect("cache key");

        let mut writer = super::super::snapshot::create_engine().expect("writer engine");
        let program = writer
            .compile_startup_program(src.to_owned(), init_path.clone())
            .expect("compile");
        let (hot_bytes, cold_bytes) = writer
            .encode_startup_program_split(&program)
            .expect("encode split");
        write_image(&cache_file, key, &hot_bytes, &cold_bytes, "", &[]).expect("write image");

        let (_hot, cold_loader) = read_image(&cache_file, key).expect("mmap read_image");

        // Simulate an external process truncating the same inode in place while mapped.
        OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&cache_file)
            .expect("truncate in place");

        // Must return Err cleanly without raising SIGBUS.
        assert!(
            cold_loader().is_err(),
            "in-place truncated cold image must fail cleanly without SIGBUS"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_concurrent_same_path_never_corrupts_or_fails() {
        let dir =
            std::env::temp_dir().join(format!("rvi-atomic-concurrent-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        let target = dir.join("prelude.image");
        let threads = 8usize;
        let barrier = Arc::new(std::sync::Barrier::new(threads));

        std::thread::scope(|s| {
            for tid in 0..threads {
                let target = target.clone();
                let barrier = Arc::clone(&barrier);
                s.spawn(move || {
                    let payload = vec![(tid as u8) + 1; 64 * 1024];
                    let checksum = xxh3_128(&payload).to_le_bytes();
                    barrier.wait();
                    for iter in 0..20 {
                        write_atomic(&target, &mut |file| {
                            file.write_all(&checksum)?;
                            file.write_all(&payload)
                        })
                        .unwrap_or_else(|e| {
                            panic!("tid={tid} iter={iter} write_atomic failed: {e}")
                        });
                        let bytes = fs::read(&target).expect("read written target");
                        assert_eq!(
                            bytes.len(),
                            16 + payload.len(),
                            "tid={tid} iter={iter} truncated file: {} B",
                            bytes.len()
                        );
                        let expected = xxh3_128(&bytes[16..]).to_le_bytes();
                        assert_eq!(
                            &bytes[..16],
                            &expected,
                            "tid={tid} iter={iter} checksum mismatch from concurrent tmp collision"
                        );
                    }
                });
            }
        });

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unit_tests_never_use_user_cache_dir() {
        assert!(steel_cache_dir().is_none());
    }

    /// Dump compiled VM instructions for `runtime/scm/rvim/*.scm` and (optionally)
    /// `REOVIM_STEEL_BYTECODE_INIT` (e.g. a user `init.scm` config) to
    /// `REOVIM_STEEL_BYTECODE_OUT`. Used by `tests/steel/compare_bytecode_dumps.py`.
    #[test]
    #[ignore]
    fn dump_steel_bytecode() {
        let out_path = PathBuf::from(
            std::env::var("REOVIM_STEEL_BYTECODE_OUT")
                .expect("REOVIM_STEEL_BYTECODE_OUT must be set"),
        );
        let runtime_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("crates dir")
            .parent()
            .expect("repo root")
            .join("runtime");

        let mut dump = String::new();

        if let Ok(init_raw) = std::env::var("REOVIM_STEEL_BYTECODE_INIT") {
            let init_path = PathBuf::from(init_raw);
            let cfg_dir = init_path
                .parent()
                .expect("init.scm parent dir")
                .to_path_buf();
            let mut engine = super::super::snapshot::create_engine().expect("create_engine");
            engine
                .register_source_module_resolver(RootsResolver(vec![cfg_dir, runtime_dir.clone()]));
            let init_src = fs::read_to_string(&init_path).expect("read init.scm");
            let prog = engine
                .compile_startup_program(init_src, init_path.clone())
                .unwrap_or_else(|e| panic!("compile {}: {e}", init_path.display()));
            dump.push_str("=== init.scm ===\n");
            dump.push_str(&prog.debug_bytecode_dump());
        }

        let mut rvim_files: Vec<PathBuf> = fs::read_dir(runtime_dir.join("scm/rvim"))
            .expect("read runtime/scm/rvim")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("scm"))
            .collect();
        rvim_files.sort();

        for file in rvim_files {
            let mut engine = super::super::snapshot::create_engine().expect("create_engine");
            engine.register_source_module_resolver(RootsResolver(vec![runtime_dir.clone()]));
            let src = fs::read_to_string(&file).expect("read runtime scm");
            let prog = engine
                .compile_startup_program(src, file.clone())
                .unwrap_or_else(|e| panic!("compile {}: {e}", file.display()));
            let name = file.file_name().unwrap().to_string_lossy();
            dump.push_str(&format!("=== runtime/scm/rvim/{name} ===\n"));
            dump.push_str(&prog.debug_bytecode_dump());
        }

        fs::write(&out_path, dump).expect("write bytecode dump");
    }

    #[test]
    fn split_top_level_forms_preserves_byte_offsets_and_falls_back_safely() {
        use steel::steel_vm::engine::{
            RelocatableModuleCold, RelocatableModuleHot, TopLevelUnit, split_top_level_forms,
        };

        let src = concat!(
            ";; header comment\n",
            "(define x 1)\n",
            "(require \"a.scm\")\n",
            "#| nested #| block |# comment |#\n",
            "(require \"b.scm\")\n",
            "(define y (+ x 2))\n",
        );
        let units = split_top_level_forms(src).expect("expected split units");
        assert_eq!(units.len(), 4);
        assert!(matches!(units[0], TopLevelUnit::Inline(_)));
        match &units[1] {
            TopLevelUnit::Require { spec, src: padded } => {
                assert_eq!(spec, "a.scm");
                assert_eq!(
                    padded.find("(require \"a.scm\")"),
                    src.find("(require \"a.scm\")")
                );
            }
            _ => panic!("expected require a.scm"),
        }
        match &units[2] {
            TopLevelUnit::Require { spec, src: padded } => {
                assert_eq!(spec, "b.scm");
                assert_eq!(
                    padded.find("(require \"b.scm\")"),
                    src.find("(require \"b.scm\")")
                );
            }
            _ => panic!("expected require b.scm"),
        }
        match &units[3] {
            TopLevelUnit::Inline(padded) => {
                assert_eq!(
                    padded.find("(define y (+ x 2))"),
                    src.find("(define y (+ x 2))")
                );
            }
            _ => panic!("expected trailing inline unit"),
        }

        assert_eq!(
            split_top_level_forms("(require \"only-one.scm\")\n(define x 1)\n")
                .expect("single require splits")
                .len(),
            2
        );
        assert!(split_top_level_forms("42\n").is_none());
        assert!(
            split_top_level_forms(
                "(define-syntax m (syntax-rules () ((m x) x)))\n(require \"a.scm\")\n(require \"b.scm\")\n"
            )
            .is_none()
        );
        assert!(RelocatableModuleHot::from_bytes(b"not-a-valid-module-image").is_err());
        assert!(RelocatableModuleCold::from_bytes(b"not-a-valid-module-image").is_err());
    }

    #[test]
    fn read_mod_hot_rejects_legacy_rvimod2_magic() {
        let dir = std::env::temp_dir().join(format!("rvi-rvimod2-reject-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("legacy.mod");
        let key = [0x42u8; 16];
        let mut legacy = Vec::new();
        legacy.extend_from_slice(b"RVIMOD2");
        legacy.extend_from_slice(&key);
        legacy.extend_from_slice(&[0u8; 48]);
        fs::write(&path, &legacy).expect("write legacy RVIMOD2 fixture");
        assert!(read_mod_hot(&path, key).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lazy_spans_error_backtrace_and_file_replacement_parity() {
        let dir =
            std::env::temp_dir().join(format!("rvi-b5-lazy-spans-parity-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let mod_path = dir.join("helper.scm");
        let init_path = dir.join("init.scm");
        let cache_file = dir.join("init.image");

        fs::write(
            &mod_path,
            concat!(
                "(provide mod-boom)\n",
                "(define (mod-leaf x)\n",
                "  (+ x \"not-a-num\"))\n",
                "(define (mod-boom x)\n",
                "  (mod-leaf x))\n",
            ),
        )
        .expect("write helper.scm");

        let src = concat!(
            "(require \"helper.scm\")\n",
            "(define-syntax boom-macro\n",
            "  (syntax-rules ()\n",
            "    ((boom-macro v) (+ v \"macro-bad\"))))\n",
            "(define (deep-3 x) (mod-boom x))\n",
            "(define (deep-2 x) (deep-3 x))\n",
            "(define (deep-1 x) (deep-2 x))\n",
            "(define (macro-caller x) (boom-macro x))\n",
            "(define (redef-fn x) (+ x 1))\n",
            "42\n",
        );
        fs::write(&init_path, src).expect("write init.scm");
        let key = cache_key(&init_path, src).expect("cache key");

        // 1) Reference eager engine (compiled directly from source)
        let mut eager = super::super::snapshot::create_engine().expect("eager engine");
        eager.register_source_module_resolver(RootsResolver(vec![dir.clone()]));
        let program = eager
            .compile_startup_program(src.to_owned(), init_path.clone())
            .expect("compile");
        let (hot_bytes, cold_bytes) = eager
            .encode_startup_program_split(&program)
            .expect("encode split");
        let vals_eager = eager.run_compiled_startup(program).expect("run eager");
        assert_eq!(
            vals_eager.last().map(ToString::to_string).as_deref(),
            Some("42")
        );
        write_image(&cache_file, key, &hot_bytes, &cold_bytes, "", &[]).expect("write image");

        // 2) Warm lazy-spans engine loaded from init.image
        let (hot, cold_loader) = read_image(&cache_file, key).expect("read_image");
        let mut lazy = super::super::snapshot::create_engine().expect("lazy engine");
        lazy.register_source_module_resolver(RootsResolver(vec![dir.clone()]));
        assert!(lazy.prepare_startup_hot_image(&hot));
        let vals_lazy = lazy
            .run_prepared_startup_hot_image(hot, Some(cold_loader))
            .expect("run lazy");
        assert_eq!(
            vals_lazy.last().map(ToString::to_string).as_deref(),
            Some("42")
        );

        // 3) Replace init.image atomically on disk BEFORE triggering any error —
        //    proves lazy span loader holds the original inode FD safely.
        write_image(
            &cache_file,
            [0u8; 16],
            b"replaced-hot",
            b"replaced-cold",
            "",
            &[],
        )
        .expect("replace image on disk");

        // 4) Compare error message, primary span, and full stack-trace spans across all fixtures:
        let fixtures = [
            "(deep-1 10)",                                          // deep call + module boundary
            "(macro-caller 10)",                                    // inside macro expansion
            "(begin (define (redef-fn x) (car x)) (redef-fn 123))", // after redefinition
            "(unbound-symbol-compile-err 1)",                       // compile error
        ];
        for expr in fixtures {
            let e_eager = eager
                .compile_and_run_raw_program(expr)
                .expect_err("eager must error");
            let e_lazy = lazy
                .compile_and_run_raw_program(expr)
                .expect_err("lazy must error");
            assert_eq!(
                e_lazy.to_string(),
                e_eager.to_string(),
                "error text mismatch for {expr}"
            );
            assert_eq!(
                e_lazy.span().map(|s| (s.start(), s.end())),
                e_eager.span().map(|s| (s.start(), s.end())),
                "primary span mismatch for {expr}"
            );
            let st_eager: Vec<_> = e_eager
                .stack_trace()
                .as_ref()
                .map(|st| {
                    st.trace()
                        .iter()
                        .map(|f| f.span().map(|s| (s.start(), s.end())))
                        .collect()
                })
                .unwrap_or_default();
            let st_lazy: Vec<_> = e_lazy
                .stack_trace()
                .as_ref()
                .map(|st| {
                    st.trace()
                        .iter()
                        .map(|f| f.span().map(|s| (s.start(), s.end())))
                        .collect()
                })
                .unwrap_or_default();
            assert_eq!(st_lazy, st_eager, "stack trace spans mismatch for {expr}");
            assert_eq!(
                lazy.raise_error_to_string(e_lazy),
                eager.raise_error_to_string(e_eager),
                "formatted error report mismatch for {expr}"
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parallel_pool_worker_panic_does_not_hang_wait_slot() {
        let shared = Arc::new(PoolShared {
            state: Mutex::new(PoolState {
                queue: std::collections::VecDeque::new(),
                results: vec![None, None],
                alive_workers: 1,
                shutdown: false,
            }),
            wake_workers: Condvar::new(),
            wake_main: Condvar::new(),
            compiled: AtomicUsize::new(0),
        });
        let pool = ParallelCompilePool {
            shared: Arc::clone(&shared),
            handles: Vec::new(),
        };

        // Case 1: task closure panics -> run_pool_task_guarded catches it and wakes wait_slot(0).
        let s1 = Arc::clone(&shared);
        let t1 = std::thread::spawn(move || {
            run_pool_task_guarded(&s1, 0, || panic!("simulated worker compile panic"));
        });
        assert!(pool.wait_slot(0).is_none());
        t1.join().expect("guarded worker thread should not unwind");

        // Case 2: worker exits abnormally during init -> WorkerExitGuard wakes wait_slot(1).
        let s2 = Arc::clone(&shared);
        let t2 = std::thread::spawn(move || {
            let _guard = WorkerExitGuard { shared: s2 };
            panic!("simulated worker init panic");
        });
        assert!(pool.wait_slot(1).is_none());
        assert!(t2.join().is_err());
    }

    #[test]
    fn span_chunk_lookup_reads_only_its_blocks() {
        use steel::steel_vm::engine::{SPAN_BLOCK, unpack_spans_rle_select};
        let src: String = (0..1500)
            .map(|i| format!("(define (f{i} x)\n  (+ x {i}))\n"))
            .collect();
        let dir = std::env::temp_dir().join(format!("rvi-span-chunks-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("mkdir");
        let init_path = dir.join("init.scm");
        fs::write(&init_path, &src).expect("write init.scm");
        let mut build = super::super::snapshot::create_engine().expect("build engine");
        let program = build
            .compile_startup_program(src, init_path)
            .expect("compile");
        let _ = fs::remove_dir_all(&dir);
        let (hot, _cold) = build
            .encode_startup_program_split(&program)
            .expect("encode split");
        let mut layout = None;
        StartupHotImage::from_bytes_lazy_spans(&hot, |table, rel, len| {
            layout = Some((table, rel, len));
            Arc::new(|_| Ok(Vec::new()))
        })
        .expect("decode hot");
        let (table, rel, len) = layout.expect("lazy spans");
        let mut rle = hot[rel..rel + len].to_vec();
        assert!(len > 4 * SPAN_BLOCK, "{len} B of spans fit in a few blocks");
        let full = unpack_spans_rle_select(&table.chunk_lens, &rle, None).expect("full decode");

        let lookup = |rle: &[u8], chunk: u32| {
            let mut read = 0;
            let spans = load_span_chunk(&table, len, chunk, &mut |offset, buf| {
                read += buf.len();
                buf.copy_from_slice(&rle[offset..offset + buf.len()]);
                Ok(())
            });
            (spans, read)
        };
        for chunk in 0..table.chunk_lens.len() as u32 {
            let (spans, read) = lookup(&rle, chunk);
            let spans = spans.expect("chunk lookup");
            assert_eq!(
                *spans[chunk as usize], *full[chunk as usize],
                "chunk {chunk}"
            );
            assert!(
                read <= 2 * SPAN_BLOCK,
                "chunk {chunk} read {read} B of {len}"
            );
        }

        // A changed byte fails its own block's lookups only.
        let last = table.chunk_lens.len() as u32 - 1;
        rle[0] ^= 0x40;
        assert!(
            lookup(&rle, 0).0.is_err(),
            "a changed first block must be rejected"
        );
        assert_eq!(
            *lookup(&rle, last).0.expect("last chunk")[last as usize],
            *full[last as usize]
        );
    }

    #[test]
    fn lazy_spans_inplace_overwrite_and_truncate_do_not_panic_or_leak_corrupt_spans() {
        let dir =
            std::env::temp_dir().join(format!("rvi-b5-inplace-corrupt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let init_path = dir.join("init.scm");
        let cache_file = dir.join("init.image");

        let src = "(define (boom x) (+ x \"bad\"))\n42\n";
        fs::write(&init_path, src).expect("write init.scm");
        let key = cache_key(&init_path, src).expect("cache key");

        let mut build = super::super::snapshot::create_engine().expect("build engine");
        let program = build
            .compile_startup_program(src.to_owned(), init_path.clone())
            .expect("compile");
        let (hot_bytes, cold_bytes) = build
            .encode_startup_program_split(&program)
            .expect("encode split");
        write_image(&cache_file, key, &hot_bytes, &cold_bytes, "", &[]).expect("write image");

        // Locate the spans_rle bytes (the end of the hot section) so we can overwrite them
        // in-place on the same inode with syntactically valid RLE encoding out-of-range offsets.
        let spans_len = StartupHotImage::trailing_spans_len(&hot_bytes).expect("spans_len");
        let table_len = encode_table("", &[]).len() as u64;
        let spans_file_off = HEADER_LEN + table_len + (hot_bytes.len() - spans_len) as u64;

        // Case 1: in-place overwrite of spans_rle with valid RLE encoding huge out-of-range offsets.
        let (hot1, cold1) = read_image(&cache_file, key).expect("read_image 1");
        let mut eng1 = super::super::snapshot::create_engine().expect("eng1");
        assert!(eng1.prepare_startup_hot_image(&hot1));
        eng1.run_prepared_startup_hot_image(hot1, Some(cold1))
            .expect("run eng1");

        // Build a valid RLE entry: count=u16::MAX, start=0x0010_0000, delta=16, sid=0 (in-place!).
        let mut bogus_rle = Vec::with_capacity(spans_len);
        while bogus_rle.len() < spans_len {
            bogus_rle.extend_from_slice(&u16::MAX.to_le_bytes());
            bogus_rle.extend_from_slice(&0x0010_0000u32.to_le_bytes());
            bogus_rle.extend_from_slice(&16u16.to_le_bytes());
            bogus_rle.extend_from_slice(&0u16.to_le_bytes());
        }
        bogus_rle.truncate(spans_len);
        {
            use std::io::{Seek, SeekFrom, Write};
            let mut f = fs::OpenOptions::new()
                .write(true)
                .open(&cache_file)
                .expect("open in-place");
            f.seek(SeekFrom::Start(spans_file_off)).expect("seek");
            f.write_all(&bogus_rle).expect("overwrite spans in-place");
        }

        let err1 = eng1
            .compile_and_run_raw_program("(boom 1)")
            .expect_err("boom must error");
        let rendered1 = eng1.raise_error_to_string(err1.clone());
        assert!(
            err1.span()
                .is_none_or(|s| s.start() == 0 && s.end() == 0 && s.source_id().is_none()),
            "corrupted in-place span bytes must be rejected by checksum, got {:?} (rendered={:?})",
            err1.span(),
            rendered1
        );
        assert!(
            rendered1.is_none(),
            "corrupted spans must not render bogus source lines"
        );

        // Case 2: in-place truncate of the backing file on the same inode.
        write_image(&cache_file, key, &hot_bytes, &cold_bytes, "", &[]).expect("rewrite image");
        let (hot2, cold2) = read_image(&cache_file, key).expect("read_image 2");
        let mut eng2 = super::super::snapshot::create_engine().expect("eng2");
        assert!(eng2.prepare_startup_hot_image(&hot2));
        eng2.run_prepared_startup_hot_image(hot2, Some(cold2))
            .expect("run eng2");
        {
            let f = fs::OpenOptions::new()
                .write(true)
                .open(&cache_file)
                .expect("open for truncate");
            f.set_len(0).expect("truncate in-place");
        }
        let err2 = eng2
            .compile_and_run_raw_program("(boom 1)")
            .expect_err("boom must error after truncate");
        let rendered2 = eng2.raise_error_to_string(err2.clone());
        assert!(
            err2.span()
                .is_none_or(|s| s.start() == 0 && s.end() == 0 && s.source_id().is_none()),
            "truncated span loader must degrade to empty span, got {:?}",
            err2.span()
        );
        assert!(rendered2.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn startup_hot_image_fallback_loader_releases_mmap_backing() {
        let dir = std::env::temp_dir().join(format!("rvi-b5-fallback-mmap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let init_path = dir.join("init.scm");

        let src = "(define (f x) (+ x 1))\n(f 41)\n";
        fs::write(&init_path, src).expect("write init.scm");

        let mut build = super::super::snapshot::create_engine().expect("build engine");
        let program = build
            .compile_startup_program(src.to_owned(), init_path.clone())
            .expect("compile");
        let (hot_bytes, _cold_bytes) = build
            .encode_startup_program_split(&program)
            .expect("encode split");

        let backing: Arc<Vec<u8>> = Arc::new(hot_bytes);
        let dyn_backing: Arc<dyn AsRef<[u8]> + Send + Sync> = backing.clone();
        let hot = StartupHotImage::from_mapped_bytes(dyn_backing, 0, backing.len())
            .expect("from_mapped_bytes");
        assert!(Arc::strong_count(&backing) > 1);

        let mut eng = super::super::snapshot::create_engine().expect("eng");
        assert!(eng.prepare_startup_hot_image(&hot));
        eng.run_prepared_startup_hot_image(hot, None)
            .expect("run fallback");

        assert_eq!(
            Arc::strong_count(&backing),
            1,
            "fallback lazy spans loader must not retain mapped backing after startup"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
