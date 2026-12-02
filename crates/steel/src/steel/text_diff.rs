//! Steel binding to the same xdiff engine used by `vim.text.diff`.

use std::borrow::Cow;

use steel::primitives::bytevectors::bytes_to_list;
use steel::rvals::{FromSteelVal, SteelByteVector, SteelVector};
use steel::steel_vm::VmCore;
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::{SteelErr, SteelVal};
use xdiff::{EmitConfig, Params};

use crate::linematch::{File, linematch_nbuffers};
use crate::steel::convert::{bytes_to_steel_string, steel_str_to_bytes};
use crate::steel::runtime::generic;

#[derive(Default)]
struct Options<'a> {
    params: Params<'a>,
    emit: EmitConfig,
    indices: bool,
    linematch: isize,
    on_hunk: Option<&'a SteelVal>,
}

impl<'a> Options<'a> {
    fn parse(input: Option<&'a SteelVal>) -> Result<Self, SteelErr> {
        let mut options = Self::default();
        let Some(input) = input else {
            return Ok(options);
        };
        let SteelVal::HashMapV(entries) = input else {
            return Err(generic("text-diff: options must be a hash"));
        };
        for (key, value) in entries.iter() {
            let SteelVal::StringV(key) = key else {
                return Err(generic("text-diff: option keys must be strings"));
            };
            let invalid = || generic(format!("text-diff: invalid value for {key}"));
            let flag = match key.as_str() {
                "result_type" => {
                    options.indices = match value {
                        SteelVal::StringV(s) if s.as_str() == "unified" => false,
                        SteelVal::StringV(s) if s.as_str() == "indices" => true,
                        _ => return Err(invalid()),
                    };
                    continue;
                }
                "algorithm" => {
                    options.params.flags |= match value {
                        SteelVal::StringV(s) => match s.as_str() {
                            "myers" => 0,
                            "minimal" => xdiff::XDF_NEED_MINIMAL,
                            "patience" => xdiff::XDF_PATIENCE_DIFF,
                            "histogram" => xdiff::XDF_HISTOGRAM_DIFF,
                            _ => return Err(invalid()),
                        },
                        _ => return Err(invalid()),
                    };
                    continue;
                }
                "ctxlen" | "interhunkctxlen" => {
                    let SteelVal::IntV(n) = value else {
                        return Err(invalid());
                    };
                    if key.as_str() == "ctxlen" {
                        options.emit.ctxlen = *n;
                    } else {
                        options.emit.interhunkctxlen = *n;
                    }
                    continue;
                }
                "linematch" => {
                    options.linematch = match value {
                        SteelVal::BoolV(true) => isize::MAX,
                        SteelVal::BoolV(false) => 0,
                        SteelVal::IntV(n) => *n,
                        _ => return Err(invalid()),
                    };
                    continue;
                }
                "on_hunk" => {
                    if !value.is_function() {
                        return Err(invalid());
                    }
                    options.on_hunk = Some(value);
                    continue;
                }
                "ignore_whitespace" => xdiff::XDF_IGNORE_WHITESPACE,
                "ignore_whitespace_change" => xdiff::XDF_IGNORE_WHITESPACE_CHANGE,
                "ignore_whitespace_change_at_eol" => xdiff::XDF_IGNORE_WHITESPACE_AT_EOL,
                "ignore_cr_at_eol" => xdiff::XDF_IGNORE_CR_AT_EOL,
                "ignore_blank_lines" => xdiff::XDF_IGNORE_BLANK_LINES,
                "indent_heuristic" => xdiff::XDF_INDENT_HEURISTIC,
                _ => return Err(generic(format!("text-diff: unknown option {key}"))),
            };
            match value {
                SteelVal::BoolV(true) => options.params.flags |= flag,
                SteelVal::BoolV(false) => {}
                _ => return Err(invalid()),
            }
        }
        Ok(options)
    }
}

fn bytes(value: &SteelVal) -> Result<Cow<'_, [u8]>, SteelErr> {
    match value {
        SteelVal::StringV(text) => Ok(steel_str_to_bytes(text.as_str())),
        SteelVal::ByteVector(bytes) => Ok(Cow::Owned(Vec::from_steelval(&bytes_to_list(bytes)?)?)),
        _ => Err(generic("text-diff: inputs must be strings or bytevectors")),
    }
}

fn coordinates(start: [i32; 2], count: [i32; 2]) -> [SteelVal; 4] {
    let position = |side: usize| start[side] as isize + isize::from(count[side] > 0);
    [
        SteelVal::IntV(position(0)),
        SteelVal::IntV(count[0] as isize),
        SteelVal::IntV(position(1)),
        SteelVal::IntV(count[1] as isize),
    ]
}

fn append_indices(
    hunks: &mut Vec<SteelVal>,
    files: [File; 2],
    start: [i32; 2],
    count: [i32; 2],
    options: &Options<'_>,
) {
    let total = count[0] as isize + count[1] as isize;
    let mut append = |start, count| {
        hunks.push(SteelVal::VectorV(SteelVector::from_iter(coordinates(
            start, count,
        ))));
    };
    if options.linematch <= 0 || total > options.linematch {
        append(start, count);
        return;
    }
    let ignore_white = options.params.flags & xdiff::XDF_IGNORE_WHITESPACE != 0;
    // SAFETY: files borrow both live xdiff input slices. The emitted hunk coordinates
    // select ranges within those slices.
    let decisions = unsafe {
        let hunks = [
            files[0].fastforward_buf_to_lnum(start[0] + 1),
            files[1].fastforward_buf_to_lnum(start[1] + 1),
        ];
        linematch_nbuffers(&hunks, &count, ignore_white)
    };
    if decisions.is_empty() {
        append(start, count);
        return;
    }
    let mut start = start;
    for block in decisions.chunk_by(|a, b| a == b) {
        let len = block.len() as i32;
        let count = [len * (block[0] & 1), len * ((block[0] >> 1) & 1)];
        append(start, count);
        start[0] += count[0];
        start[1] += count[1];
    }
}

fn diff(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let ([left, right] | [left, right, _]) = args else {
        return Err(generic(
            "text-diff: expected two inputs and optional options",
        ));
    };
    let a = bytes(left)?;
    let b = bytes(right)?;
    if a.len().max(b.len()) > i32::MAX as usize {
        return Err(generic("text-diff: input too large"));
    }
    let options = Options::parse(args.get(2))?;
    let failed = |_| generic("text-diff: diff operation failed");
    if let Some(callback) = options.on_hunk {
        let callback = callback.as_rooted();
        let mut callback_error = None;
        let result = xdiff::diff_hunks(&a, &b, &options.params, &options.emit, |a, ca, b, cb| {
            let args = coordinates([a, b], [ca, cb]).to_vec();
            match ctx.call_function_reentrant(callback.value(), args) {
                Ok(SteelVal::IntV(code)) => code as i32,
                Ok(SteelVal::NumV(code)) => code as i32,
                Ok(_) => 0,
                Err(error) => {
                    callback_error = Some(error);
                    -1
                }
            }
        });
        if let Some(error) = callback_error {
            return Err(error);
        }
        result.map_err(failed)?;
        return Ok(SteelVal::Void);
    }
    if options.indices {
        let file = |bytes: &[u8]| File {
            data: bytes.as_ptr().cast_mut(),
            size: bytes.len() as i32,
        };
        let files = [file(&a), file(&b)];
        let mut hunks = Vec::new();
        xdiff::diff_hunks(&a, &b, &options.params, &options.emit, |a, ca, b, cb| {
            append_indices(&mut hunks, files, [a, b], [ca, cb], &options);
            0
        })
        .map_err(failed)?;
        return Ok(SteelVal::VectorV(SteelVector::from_iter(hunks)));
    }

    let mut output = Vec::new();
    xdiff::diff_unified(&a, &b, &options.params, &options.emit, |segments| {
        for segment in segments {
            output.extend_from_slice(segment);
        }
        0
    })
    .map_err(failed)?;
    if matches!((left, right), (SteelVal::StringV(_), SteelVal::StringV(_))) {
        return Ok(SteelVal::StringV(bytes_to_steel_string(&output)));
    }
    Ok(match String::from_utf8(output) {
        Ok(text) => SteelVal::StringV(bytes_to_steel_string(text.as_bytes())),
        Err(error) => SteelVal::ByteVector(SteelByteVector::new(error.into_bytes())),
    })
}

fn text_diff(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    Some(diff(ctx, args))
}

pub(super) fn module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/diff");
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "text-diff",
        aliases: &[],
        func: BuiltInFunctionType::Context(text_diff),
        arity: Arity::Range(2, 3),
        doc: None,
        is_const: false,
        signature: None,
    });
    module
}

#[cfg(test)]
mod tests {
    use super::*;
    use steel::steel_vm::engine::Engine;

    #[test]
    fn native_diff_matches_editor_hunk_coordinates_and_unified_output() {
        let mut engine = Engine::new();
        engine.register_module(module());
        let results = engine
            .compile_and_run_raw_program(
                r#"
(require-builtin rvim/diff)
(define original "alpha\nbeta\n")
(define edited "alpha\ninsert\nbeta\n")
(define indices (hash "result_type" "indices" "algorithm" "histogram"))
(define callback-hunk (box #f))
(text-diff original edited
           (hash "on_hunk" (lambda (a ca b cb) (set-box! callback-hunk (vector a ca b cb)))))
(and (equal? (text-diff original edited indices) (vector (vector 1 0 2 1)))
     (equal? (text-diff edited original indices) (vector (vector 2 1 1 0)))
     (equal? (unbox callback-hunk) (vector 1 0 2 1))
     (equal? (text-diff "header\nfunction aa() {}\nfooter\n"
                        "header\nignored\nfunction bb() {}\nfooter\n"
                        (hash "result_type" "indices" "linematch" #t))
             (vector (vector 1 0 2 1) (vector 2 1 3 1)))
     (equal? (text-diff "old\n" "new\n") "@@ -1 +1 @@\n-old\n+new\n")
     (equal? (text-diff "alpha \n" "alpha\n" (hash "ignore_whitespace_change_at_eol" #t)) ""))
"#,
            )
            .expect("native text-diff evaluates");
        assert_eq!(results.last(), Some(&SteelVal::BoolV(true)));
    }
}
