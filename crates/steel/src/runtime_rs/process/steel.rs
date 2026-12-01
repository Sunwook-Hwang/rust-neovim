//! Steel bindings to the Rust system-process owner. Editor jobs remain Vimscript builtins.

use super::{Output, System, SystemCompleted, SystemInput, SystemOptions, SystemOutput, system};
use crate::runtime_rs::uv::steel::{
    Result, RootedCallback, absent, bind, bytes, error_text, field, integer, invalid, lua_bytes,
    record, uv,
};
use ::steel::{
    SteelVal,
    rvals::{Custom, FromSteelVal, IntoSteelVal},
    steel_vm::{
        VmCore,
        builtin::{Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition},
    },
};
use std::ffi::OsString;

#[derive(Clone)]
struct SystemHandle(System);
impl Custom for SystemHandle {}

fn os_string(value: &SteelVal) -> Result<OsString> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Ok(OsString::from_vec(bytes(value)?))
    }
    #[cfg(not(unix))]
    {
        String::from_utf8(bytes(value)?)
            .map(Into::into)
            .map_err(|_| invalid("expected a UTF-8 process argument"))
    }
}

fn option<T>(
    options: &SteelVal,
    key: &str,
    convert: impl FnOnce(&SteelVal) -> Result<T>,
) -> Result<Option<T>> {
    field(options, key)?
        .filter(|value| !absent(value))
        .map(convert)
        .transpose()
}

fn input_bytes(value: &SteelVal) -> Result<Vec<u8>> {
    if let Ok(bytes) = bytes(value) {
        return Ok(bytes);
    }
    let mut joined = Vec::new();
    for line in Vec::<SteelVal>::from_steelval(value)? {
        joined.extend(bytes(&line)?);
        joined.push(b'\n');
    }
    Ok(joined)
}

/// Holds back a UTF-8 sequence split across pipe reads so each chunk reaches
/// the callback whole. Invalid bytes pass through raw, as in `vim.system`.
#[derive(Default)]
struct Utf8StreamDecoder {
    pending: Vec<u8>,
}

impl Utf8StreamDecoder {
    fn push(&mut self, chunk: &[u8]) -> Vec<u8> {
        let mut buf = std::mem::take(&mut self.pending);
        buf.extend_from_slice(chunk);
        let mut start = 0;
        while let Err(err) = std::str::from_utf8(&buf[start..]) {
            match err.error_len() {
                Some(invalid_len) => start += err.valid_up_to() + invalid_len,
                None => {
                    self.pending = buf.split_off(start + err.valid_up_to());
                    break;
                }
            }
        }
        buf
    }

    fn finish(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.pending)
    }
}

fn output(value: &SteelVal) -> Result<SystemOutput> {
    if absent(value) {
        return Ok(SystemOutput::Disabled);
    }
    if matches!(value, SteelVal::BoolV(true)) {
        return Ok(SystemOutput::Capture);
    }
    let callback = RootedCallback::new(value)?;
    let mut decoder = Utf8StreamDecoder::default();
    let handler: Output = Box::new(move |result| match result {
        Ok(Some(chunk)) => {
            let data = decoder.push(chunk);
            if !data.is_empty() {
                callback.fast(&[SteelVal::Void, lua_bytes(data)]);
            }
        }
        Ok(None) => {
            let tail = decoder.finish();
            if !tail.is_empty() {
                callback.fast(&[SteelVal::Void, lua_bytes(tail)]);
            }
            callback.fast(&[SteelVal::Void, SteelVal::Void]);
        }
        Err(error) => {
            callback.result(Err(error), |_: Option<&[u8]>| Ok(SteelVal::Void));
        }
    });
    Ok(SystemOutput::Callback(handler))
}

fn output_option(options: &SteelVal, key: &str) -> Result<SystemOutput> {
    field(options, key)?.map_or(Ok(SystemOutput::Capture), output)
}

fn environment(value: &SteelVal) -> Result<Vec<(String, String)>> {
    let SteelVal::HashMapV(map) = value else {
        return Err(invalid("env must be a hash table"));
    };
    map.iter()
        .map(|(key, value)| {
            let key = String::from_steelval(key)?;
            let value = match value {
                SteelVal::StringV(value) => value.to_string(),
                SteelVal::IntV(_) | SteelVal::NumV(_) => value.to_string(),
                _ => return Err(invalid("env values must be strings or numbers")),
            };
            Ok((key, value))
        })
        .collect()
}

fn completed(result: SystemCompleted) -> Result<SteelVal> {
    record([
        ("code", result.code.into_steelval()?),
        ("signal", i64::from(result.signal).into_steelval()?),
        ("stdout", result.stdout.map_or(SteelVal::Void, lua_bytes)),
        ("stderr", result.stderr.map_or(SteelVal::Void, lua_bytes)),
    ])
}

fn spawn_error(
    error: crate::runtime_rs::uv::error::UvError,
    cmd: Option<&std::ffi::CStr>,
    cwd: Option<&std::ffi::CStr>,
) -> ::steel::SteelErr {
    let mut message = error_text(error);
    if let Some(cwd) = cwd.filter(|cwd| crate::runtime_rs::uv::fs::stat(cwd).is_err()) {
        message.push_str(&format!(" (cwd): '{}'", cwd.to_string_lossy()));
    } else if let Some(cmd) = cmd {
        // SAFETY: cmd is a live C string; a null output requests only the boolean result.
        let executable = unsafe {
            crate::filesystem::reovim_os_can_exe(cmd.as_ptr().cast(), std::ptr::null_mut(), true)
        };
        if !executable {
            message.push_str(&format!(" (cmd): '{}'", cmd.to_string_lossy()));
        }
    }
    invalid(message)
}

pub(crate) fn build_system_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/system");
    bind!(module, "system-run", 1, 3, |args| {
        let argv = Vec::<SteelVal>::from_steelval(&args[0])?;
        let cmd = argv
            .first()
            .map(crate::runtime_rs::uv::steel::path)
            .transpose()?;
        let argv = argv.iter().map(os_string).collect::<Result<Vec<_>>>()?;
        let options = args.get(1).unwrap_or(&SteelVal::Void);
        let cwd = option(options, "cwd", crate::runtime_rs::uv::steel::path)?;
        let stdin = match field(options, "stdin")? {
            Some(SteelVal::BoolV(true)) => SystemInput::Pipe,
            Some(value) if !absent(value) => SystemInput::Bytes(input_bytes(value)?),
            _ => SystemInput::Disabled,
        };
        let callback = args
            .get(2)
            .filter(|value| !absent(value))
            .map(RootedCallback::new)
            .transpose()?;
        let callback = callback.map(|callback| -> Box<dyn FnOnce(SystemCompleted)> {
            Box::new(move |result| match completed(result) {
                Ok(result) => callback.fast(&[result]),
                Err(_) => callback.fast(&[SteelVal::Void]),
            })
        });
        system(
            argv,
            SystemOptions {
                cwd: option(options, "cwd", os_string)?.map(Into::into),
                env: option(options, "env", environment)?,
                clear_env: option(options, "clear_env", bool::from_steelval)?.unwrap_or_default(),
                stdin,
                stdout: output_option(options, "stdout")?,
                stderr: output_option(options, "stderr")?,
                text: option(options, "text", bool::from_steelval)?.unwrap_or_default(),
                timeout_ms: option(options, "timeout", integer)?,
                detached: option(options, "detach", bool::from_steelval)?.unwrap_or_default(),
            },
            callback,
        )
        .map_err(|error| spawn_error(error, cmd.as_deref(), cwd.as_deref()))
        .and_then(|system| SystemHandle(system).into_steelval())
    });
    bind!(module, "system-pid", 1, 1, |args| {
        i64::from(SystemHandle::from_steelval(&args[0])?.0.pid).into_steelval()
    });
    bind!(module, "system-kill", 2, 2, |args| {
        let signal = if let Some(name) = args[1].as_string() {
            match name.to_ascii_lowercase().as_str() {
                "sigterm" | "term" => 15,
                "sigkill" | "kill" => 9,
                "sigint" | "int" => 2,
                "sighup" | "hup" => 1,
                _ => return Err(invalid("unknown signal name")),
            }
        } else {
            integer(&args[1])?
        };
        let _ = SystemHandle::from_steelval(&args[0])?.0.kill(signal);
        Ok(SteelVal::Void)
    });
    bind!(module, "system-write", 1, 2, |args| {
        let system = SystemHandle::from_steelval(&args[0])?;
        let data = args
            .get(1)
            .filter(|value| !absent(value))
            .map(input_bytes)
            .transpose()?;
        if !system.0.has_stdin {
            return Err(invalid("stdin has not been opened on this object"));
        }
        let _ = system.0.write(data.as_deref());
        Ok(SteelVal::Void)
    });
    bind!(module, "system-is-closing", 1, 1, |args| {
        Ok(SteelVal::BoolV(
            SystemHandle::from_steelval(&args[0])?.0.is_closing(),
        ))
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "system-wait",
        aliases: &[],
        func: BuiltInFunctionType::Context(system_wait),
        arity: Arity::Range(1, 2),
        doc: None,
        is_const: false,
        signature: None,
    });
    module
}

fn system_wait(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    let _vm = crate::steel::push_vm_core(ctx);
    Some(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if !(1..=2).contains(&args.len()) {
                return Err(invalid("system-wait: incorrect argument count"));
            }
            if !crate::steel::is_deferred_safe() {
                return Err(invalid(
                    "E5560: system-wait must not be called in a fast event context",
                ));
            }
            let system = SystemHandle::from_steelval(&args[0])?;
            let timeout = args
                .get(1)
                .filter(|value| !absent(value))
                .map(integer)
                .transpose()?;
            uv(system.0.wait(timeout))?.map_or(Ok(SteelVal::Void), completed)
        }))
        .unwrap_or_else(|_| Err(invalid("panic in system-wait"))),
    )
}

#[cfg(test)]
mod tests {
    use super::Utf8StreamDecoder;

    #[test]
    fn decoder_reassembles_split_hangul_across_chunks() {
        let mut dec = Utf8StreamDecoder::default();
        let bytes = "한글테스트\n".as_bytes();
        assert!(dec.push(&bytes[..2]).is_empty());
        assert_eq!(dec.push(&bytes[2..]), bytes);
        assert!(dec.finish().is_empty());
    }

    #[test]
    fn decoder_reassembles_byte_by_byte_multibyte_utf8() {
        let mut dec = Utf8StreamDecoder::default();
        let mut out = Vec::new();
        for b in "가😀나".as_bytes() {
            out.extend(dec.push(std::slice::from_ref(b)));
        }
        assert!(dec.finish().is_empty());
        assert_eq!(out, "가😀나".as_bytes());
    }

    #[test]
    fn decoder_keeps_euckr_bytes_raw() {
        let mut dec = Utf8StreamDecoder::default();
        let raw = b"head\n\xc7\xd1\xb1\xdb\ntail\n";
        assert_eq!(dec.push(raw), raw);
        assert!(dec.finish().is_empty());
    }

    #[test]
    fn decoder_flushes_truncated_utf8_tail_raw_on_eof() {
        let mut dec = Utf8StreamDecoder::default();
        assert_eq!(dec.push(b"ok\xed\x95"), b"ok");
        assert_eq!(dec.finish(), b"\xed\x95");
        assert!(dec.finish().is_empty());
    }
}
