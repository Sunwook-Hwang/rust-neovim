use super::{
    Result, RootedCallback, absent, bind, bytes, field, integer, invalid, lua_bytes, luv_result,
    luv_result_or_false, path, record, string,
};
use crate::steel::{free_ref, ref_value, register_ref};
use crate::{
    filesystem::{Stat, operations::Owner},
    runtime_rs::uv::{
        error::UvResult,
        fs::{self, DirEntry, FsRequest},
    },
};
use ::steel::{
    SteelVal,
    rvals::{Custom, FromSteelVal, IntoSteelVal},
    steel_vm::builtin::BuiltInModule,
};
use std::{
    cell::RefCell,
    ffi::{CStr, CString},
    rc::Rc,
    vec::IntoIter,
};

#[allow(dead_code)]
struct SteelFsRequest(FsRequest);
fn steel_fs_req(req: FsRequest) -> Result<SteelVal> {
    SteelFsRequest(req).into_steelval()
}

impl Custom for SteelFsRequest {
    fn fmt(&self) -> Option<std::result::Result<String, std::fmt::Error>> {
        let status = if self.0.is_pending() {
            "pending"
        } else {
            "complete"
        };
        Some(Ok(format!("#<uv-fs-request {status}>")))
    }
}

#[derive(Clone)]
struct Scan(Rc<RefCell<ScanState>>);
impl Custom for Scan {}

struct ScanState {
    entries: IntoIter<DirEntry>,
    request: Option<FsRequest>,
}

impl Scan {
    fn new(entries: Vec<DirEntry>) -> Self {
        Self(Rc::new(RefCell::new(ScanState {
            entries: entries.into_iter(),
            request: None,
        })))
    }
}

struct RootedScan(i32);

impl RootedScan {
    fn value(&self) -> Result<SteelVal> {
        ref_value(self.0).ok_or_else(|| invalid("scandir request is no longer rooted"))
    }
}

impl Drop for RootedScan {
    fn drop(&mut self) {
        free_ref(self.0);
    }
}

fn scandir(args: &[SteelVal], triple_error: bool) -> Result<SteelVal> {
    let path = path(&args[0])?;
    let Some(callback) = args.get(1).filter(|value| !absent(value)) else {
        let res = fs::scan(&path);
        return if triple_error {
            luv_result(res, &[&path], |entries| Scan::new(entries).into_steelval())
        } else {
            luv_result_or_false(res, |entries| Scan::new(entries).into_steelval())
        };
    };
    let callback = RootedCallback::new(callback)?;
    let scan = Scan::new(Vec::new());
    let value = scan.clone().into_steelval()?;
    let rooted = RootedScan(register_ref(value.clone())?);
    let path_owned = path.clone();
    let completion = scan.clone();
    let submitted = fs::scandir_async(&path, move |result| {
        callback.luv_result(result, &[&path_owned], move |entries| {
            completion.0.borrow_mut().entries = entries.into_iter();
            rooted.value()
        });
    });
    if triple_error {
        luv_result(submitted, &[&path], |request| {
            scan.0.borrow_mut().request = Some(request);
            Ok(value)
        })
    } else {
        luv_result_or_false(submitted, |request| {
            scan.0.borrow_mut().request = Some(request);
            Ok(value)
        })
    }
}

fn kind(mode: u64) -> &'static str {
    match mode & 0o170000 {
        0o010000 => "fifo",
        0o020000 => "char",
        0o040000 => "directory",
        0o060000 => "block",
        0o100000 => "file",
        0o120000 => "link",
        0o140000 => "socket",
        _ => "unknown",
    }
}

fn stat(value: Stat) -> Result<SteelVal> {
    let time = |i: usize| {
        #[allow(clippy::unnecessary_cast)]
        record([
            ("sec", (value.times[i][0] as i64).into_steelval()?),
            ("nsec", (value.times[i][1] as i64).into_steelval()?),
        ])
    };
    record([
        ("dev", value.device.into_steelval()?),
        ("mode", value.mode.into_steelval()?),
        ("nlink", value.links.into_steelval()?),
        ("uid", value.uid.into_steelval()?),
        ("gid", value.gid.into_steelval()?),
        ("rdev", value.special_device.into_steelval()?),
        ("ino", value.inode.into_steelval()?),
        ("size", value.size.into_steelval()?),
        ("blksize", value.block_size.into_steelval()?),
        ("blocks", value.blocks.into_steelval()?),
        ("flags", value.flags.into_steelval()?),
        ("gen", value.generation.into_steelval()?),
        ("atime", time(0)?),
        ("mtime", time(1)?),
        ("ctime", time(2)?),
        ("birthtime", time(3)?),
        ("type", kind(value.mode).to_owned().into()),
    ])
}

fn path_value(path: CString) -> Result<SteelVal> {
    Ok(string(&path))
}

type Complete<T> = Box<dyn FnOnce(UvResult<T>)>;

fn operation_with<T: 'static>(
    callback: Option<&SteelVal>,
    paths: &[&CStr],
    sync: impl FnOnce() -> UvResult<T>,
    dispatch: impl FnOnce(Complete<T>) -> UvResult<FsRequest>,
    convert: fn(T) -> Result<SteelVal>,
    triple_error: bool,
) -> Result<SteelVal> {
    match callback.filter(|value| !absent(value)) {
        None => {
            if triple_error {
                luv_result(sync(), paths, convert)
            } else {
                luv_result_or_false(sync(), convert)
            }
        }
        Some(callback) => {
            let callback = RootedCallback::new(callback)?;
            let owned_paths: Vec<CString> = paths.iter().map(|path| (*path).to_owned()).collect();
            let submitted = dispatch(Box::new(move |result| {
                let paths: Vec<&CStr> = owned_paths.iter().map(CString::as_c_str).collect();
                callback.luv_result(result, &paths, convert);
            }));
            if triple_error {
                luv_result(submitted, paths, steel_fs_req)
            } else {
                luv_result_or_false(submitted, steel_fs_req)
            }
        }
    }
}

fn operation<T: 'static>(
    callback: Option<&SteelVal>,
    paths: &[&CStr],
    sync: impl FnOnce() -> UvResult<T>,
    dispatch: impl FnOnce(Complete<T>) -> UvResult<FsRequest>,
    convert: fn(T) -> Result<SteelVal>,
) -> Result<SteelVal> {
    operation_with(callback, paths, sync, dispatch, convert, false)
}

fn operation_result<T: 'static>(
    callback: Option<&SteelVal>,
    paths: &[&CStr],
    sync: impl FnOnce() -> UvResult<T>,
    dispatch: impl FnOnce(Complete<T>) -> UvResult<FsRequest>,
    convert: fn(T) -> Result<SteelVal>,
) -> Result<SteelVal> {
    operation_with(callback, paths, sync, dispatch, convert, true)
}

fn optional_argument<T>(
    args: &[SteelVal],
    index: usize,
    parse: impl FnOnce(&SteelVal) -> Result<T>,
) -> Result<(Option<T>, Option<&SteelVal>)> {
    let value = args.get(index);
    if args.len() == index + 1 && value.is_some_and(SteelVal::is_function) {
        return Ok((None, value));
    }
    Ok((
        value
            .filter(|value| !absent(value))
            .map(parse)
            .transpose()?,
        args.get(index + 1),
    ))
}

fn scalar(_: i32) -> Result<SteelVal> {
    Ok(SteelVal::BoolV(true))
}

fn access_mode(value: &SteelVal) -> Result<i32> {
    if value.as_string().is_none() {
        return integer(value);
    }
    String::from_steelval(value)?
        .bytes()
        .try_fold(0, |mode, value| {
            Ok(mode
                | match value {
                    b'R' | b'r' => 4,
                    b'W' | b'w' => 2,
                    b'X' | b'x' => 1,
                    _ => return Err(invalid("Unknown character in access mode string")),
                })
        })
}

fn access_result(result: UvResult<i32>) -> UvResult<bool> {
    Ok(result.is_ok())
}

fn flags(value: &SteelVal, names: &[(&str, i32)]) -> Result<i32> {
    if !matches!(value, SteelVal::HashMapV(_)) {
        return integer(value);
    }
    names.iter().try_fold(0, |set, (name, flag)| {
        Ok(if field(value, name)?.is_some_and(|value| !absent(value)) {
            set | flag
        } else {
            set
        })
    })
}

fn write_bytes(value: &SteelVal) -> Result<Vec<u8>> {
    match value {
        SteelVal::ListV(values)
            if values
                .iter()
                .all(|value| matches!(value, SteelVal::StringV(_) | SteelVal::ByteVector(_))) =>
        {
            let mut data = Vec::new();
            for value in values.iter() {
                data.extend(bytes(value)?);
            }
            Ok(data)
        }
        _ => bytes(value),
    }
}

fn open_flags(value: &SteelVal) -> Result<i32> {
    if value.as_string().is_none() {
        return integer(value);
    }
    let flags = String::from_steelval(value)?;
    fs::open_flags(&flags).ok_or_else(|| invalid("invalid file open flags"))
}

macro_rules! path_operation {
    ($module:expr, $name:literal, $sync:ident, $async:ident, $value:expr) => {
        bind!($module, $name, 1, 2, |args| {
            let path = path(&args[0])?;
            operation(
                args.get(1),
                &[&path],
                || fs::$sync(&path),
                |cb| fs::$async(&path, cb),
                $value,
            )
        });
        bind!($module, concat!($name, "-result"), 1, 2, |args| {
            let path = path(&args[0])?;
            operation_result(
                args.get(1),
                &[&path],
                || fs::$sync(&path),
                |cb| fs::$async(&path, cb),
                $value,
            )
        });
    };
}

macro_rules! path_mode_operation {
    ($module:expr, $name:literal, $sync:ident, $async:ident, $mode:expr) => {
        bind!($module, $name, 2, 3, |args| {
            let path = path(&args[0])?;
            let mode = $mode(&args[1])?;
            operation(
                args.get(2),
                &[&path],
                || fs::$sync(&path, mode),
                |cb| fs::$async(&path, mode, cb),
                scalar,
            )
        });
        bind!($module, concat!($name, "-result"), 2, 3, |args| {
            let path = path(&args[0])?;
            let mode = $mode(&args[1])?;
            operation_result(
                args.get(2),
                &[&path],
                || fs::$sync(&path, mode),
                |cb| fs::$async(&path, mode, cb),
                scalar,
            )
        });
    };
}

macro_rules! path_pair_operation {
    ($module:expr, $name:literal, $sync:ident, $async:ident) => {
        bind!($module, $name, 2, 3, |args| {
            let from = path(&args[0])?;
            let to = path(&args[1])?;
            operation(
                args.get(2),
                &[&from, &to],
                || fs::$sync(&from, &to),
                |cb| fs::$async(&from, &to, cb),
                scalar,
            )
        });
        bind!($module, concat!($name, "-result"), 2, 3, |args| {
            let from = path(&args[0])?;
            let to = path(&args[1])?;
            operation_result(
                args.get(2),
                &[&from, &to],
                || fs::$sync(&from, &to),
                |cb| fs::$async(&from, &to, cb),
                scalar,
            )
        });
    };
}

fn owner(value: &SteelVal) -> Result<Owner> {
    let id = i64::from_steelval(value)?;
    if id == -1 {
        return Ok(Owner::MAX);
    }
    Owner::try_from(id).map_err(|_| invalid("integer is out of range"))
}

pub(super) fn register(module: &mut BuiltInModule) {
    path_operation!(module, "uv-fs-stat", stat, stat_async, stat);
    path_operation!(module, "uv-fs-lstat", lstat, lstat_async, stat);
    bind!(module, "uv-fs-scandir", 1, 2, |args| {
        scandir(args, false)
    });
    bind!(module, "uv-fs-scandir-result", 1, 2, |args| {
        scandir(args, true)
    });
    path_operation!(
        module,
        "uv-fs-readlink",
        readlink,
        readlink_async,
        path_value
    );
    path_operation!(module, "uv-fs-rmdir", rmdir, rmdir_async, scalar);
    path_operation!(module, "uv-fs-unlink", unlink, unlink_async, scalar);
    bind!(module, "uv-fs-access", 2, 3, |args| {
        let path = path(&args[0])?;
        let mode = access_mode(&args[1])?;
        operation(
            args.get(2),
            &[&path],
            || access_result(fs::access(&path, mode)),
            |cb| fs::access_async(&path, mode, move |result| cb(access_result(result))),
            |allowed| Ok(SteelVal::BoolV(allowed)),
        )
    });
    path_mode_operation!(module, "uv-fs-chmod", chmod, chmod_async, integer);
    path_mode_operation!(module, "uv-fs-mkdir", mkdir, mkdir_async, integer);
    path_pair_operation!(module, "uv-fs-link", link, link_async);
    path_pair_operation!(module, "uv-fs-rename", rename, rename_async);

    bind!(module, "uv-fs-scandir-next", 1, 1, |args| {
        let scan = Scan::from_steelval(&args[0])?;
        let entry = {
            let mut state = scan.0.borrow_mut();
            if state.request.as_ref().is_some_and(FsRequest::is_pending) {
                return Err(invalid("scandir request has not completed"));
            }
            state.entries.next()
        };
        match entry {
            None => Vec::<SteelVal>::new().into_steelval(),
            Some(entry) => {
                let ty = match entry.kind {
                    1 => "file",
                    2 => "directory",
                    3 => "link",
                    4 => "fifo",
                    5 => "socket",
                    6 => "char",
                    7 => "block",
                    _ => "unknown",
                };
                vec![string(&entry.name), ty.to_owned().into()].into_steelval()
            }
        }
    });
    macro_rules! fs_op {
        ($name:literal, $min:literal, $max:literal, |$args:ident, $triple:ident| $body:block) => {
            bind!(module, $name, $min, $max, |$args| {
                let $triple = false;
                $body
            });
            bind!(module, concat!($name, "-result"), $min, $max, |$args| {
                let $triple = true;
                $body
            });
        };
    }

    fs_op!("uv-fs-open", 3, 4, |args, triple| {
        let path = path(&args[0])?;
        let flags = open_flags(&args[1])?;
        let mode = integer(&args[2])?;
        operation_with(
            args.get(3),
            &[&path],
            || fs::open(&path, flags, mode),
            |cb| fs::open_async(&path, flags, mode, cb),
            |fd| i64::from(fd).into_steelval(),
            triple,
        )
    });
    fs_op!("uv-fs-close", 1, 2, |args, triple| {
        let fd = integer(&args[0])?;
        operation_with(
            args.get(1),
            &[],
            || fs::close(fd),
            |cb| fs::close_async(fd, cb),
            scalar,
            triple,
        )
    });
    fs_op!("uv-fs-read", 2, 4, |args, triple| {
        let fd = integer(&args[0])?;
        let len = integer(&args[1])?;
        let (offset, callback) = optional_argument(args, 2, integer)?;
        let offset = offset.unwrap_or(-1);
        operation_with(
            callback,
            &[],
            || fs::read(fd, len, offset),
            |cb| fs::read_async(fd, len, offset, cb),
            |result| Ok(lua_bytes(result)),
            triple,
        )
    });
    fs_op!("uv-fs-write", 2, 4, |args, triple| {
        let fd = integer(&args[0])?;
        let data = write_bytes(&args[1])?;
        let (offset, callback) = optional_argument(args, 2, integer)?;
        let offset = offset.unwrap_or(-1);
        operation_with(
            callback,
            &[],
            || fs::write(fd, &data, offset),
            |cb| fs::write_async(fd, &data, offset, cb),
            IntoSteelVal::into_steelval,
            triple,
        )
    });
    fs_op!("uv-fs-fstat", 1, 2, |args, triple| {
        let fd = integer(&args[0])?;
        operation_with(
            args.get(1),
            &[],
            || fs::fstat(fd),
            |cb| fs::fstat_async(fd, cb),
            stat,
            triple,
        )
    });
    fs_op!("uv-fs-fchmod", 2, 3, |args, triple| {
        let fd = integer(&args[0])?;
        let mode = integer(&args[1])?;
        operation_with(
            args.get(2),
            &[],
            || fs::fchmod(fd, mode),
            |cb| fs::fchmod_async(fd, mode, cb),
            scalar,
            triple,
        )
    });
    fs_op!("uv-fs-fchown", 3, 4, |args, triple| {
        let fd = integer(&args[0])?;
        let uid = owner(&args[1])?;
        let gid = owner(&args[2])?;
        operation_with(
            args.get(3),
            &[],
            || fs::fchown(fd, uid, gid),
            |cb| fs::fchown_async(fd, uid, gid, cb),
            scalar,
            triple,
        )
    });
    fs_op!("uv-fs-realpath", 1, 2, |args, triple| {
        let path = path(&args[0])?;
        operation_with(
            args.get(1),
            &[&path],
            || fs::realpath(&path, CStr::to_owned),
            |cb| fs::realpath_async(&path, cb),
            path_value,
            triple,
        )
    });
    path_operation!(
        module,
        "uv-fs-mkdtemp",
        mkdtemp_owned,
        mkdtemp_async,
        path_value
    );
    fs_op!("uv-fs-copyfile", 2, 4, |args, triple| {
        let from = path(&args[0])?;
        let to = path(&args[1])?;
        let (flags, callback) = optional_argument(args, 2, |value| {
            flags(value, &[("excl", 1), ("ficlone", 2), ("ficlone_force", 4)])
        })?;
        let flags = flags.unwrap_or(0);
        operation_with(
            callback,
            &[&from, &to],
            || fs::copyfile(&from, &to, flags),
            |cb| fs::copyfile_async(&from, &to, flags, cb),
            scalar,
            triple,
        )
    });
    fs_op!("uv-fs-symlink", 2, 4, |args, triple| {
        let from = path(&args[0])?;
        let to = path(&args[1])?;
        let (flags, callback) = optional_argument(args, 2, |value| {
            flags(value, &[("dir", 1), ("junction", 2)])
        })?;
        let flags = flags.unwrap_or(0);
        operation_with(
            callback,
            &[&from, &to],
            || fs::symlink(&from, &to, flags),
            |cb| fs::symlink_async(&from, &to, flags, cb),
            scalar,
            triple,
        )
    });
}
