//! Convert Steel's config records to native client configuration.

use super::super::client::{
    ClientConfig, ClientFlags, OnAttach, OnDir, OnExit, OnInit, RootDir, RootMarkers,
    WorkspaceFolder,
};
use super::super::state::{ConfigFilter, StartOpts};
use super::super::transport::Cmd;
use super::*;

use crate::runtime_rs::uv::steel::field;

fn markers(value: &SteelVal) -> Result<RootMarkers> {
    sequence::<SteelVal>(value)?
        .iter()
        .map(|entry| match entry {
            SteelVal::StringV(_) => Ok(vec![text(entry)?]),
            _ => sequence::<String>(entry),
        })
        .collect()
}

fn required<'v>(hash: &'v SteelVal, key: &str) -> Result<&'v SteelVal> {
    field(hash, key)?.ok_or_else(|| invalid(format!("missing {key}")))
}

fn callbacks(value: &SteelVal) -> Result<Vec<crate::script::ScriptFn>> {
    if value.is_function() {
        Ok(vec![procedure(value)?])
    } else {
        sequence::<SteelVal>(value)?.iter().map(procedure).collect()
    }
}

#[derive(Clone)]
struct RootContinuation(OnDir);
impl ::steel::rvals::Custom for RootContinuation {}

fn on_dir(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    Some(invoke(ctx, args, 1, 2, |args| {
        let callback = RootContinuation::from_steelval(&args[0])?.0;
        callback(value(args, 1).map(text).transpose()?);
        Ok(SteelVal::Void)
    }))
}

fn parse_root(value: &SteelVal) -> Result<RootDir> {
    if !value.is_function() {
        return Ok(RootDir::Path(text(value)?));
    }
    let resolve = procedure(value)?;
    Ok(RootDir::Fn(Rc::new(move |buf, callback| {
        let execute = || -> Result<()> {
            let callback = clients::bound_value(
                RootContinuation(callback).into_steelval()?,
                SteelVal::BuiltIn(on_dir),
            )?;
            call_fn(resolve.id(), vec![SteelVal::IntV(buf.0 as isize), callback]).map(drop)
        };
        execute().map_err(|err| err.to_string())
    })))
}

fn map_callbacks<T>(
    value: Option<&SteelVal>,
    adapt: impl Fn(crate::script::ScriptFn) -> T,
) -> Result<Option<Vec<T>>> {
    Ok(value
        .map(callbacks)
        .transpose()?
        .map(|fs| fs.into_iter().map(adapt).collect()))
}

pub(super) fn to_config(value: &SteelVal) -> Result<ClientConfig> {
    let get = |key| field(value, key).map(|v| v.filter(|v| !absent(v)));
    let on_init = map_callbacks(get("on_init")?, |callback| -> OnInit {
        Rc::new(move |id, result| {
            let execute = || {
                call_fn(
                    callback.id(),
                    vec![clients::client_value(id)?, to_val(result)?],
                )
            };
            execute().map(drop).map_err(|err| err.to_string())
        })
    })?;
    let on_attach = map_callbacks(get("on_attach")?, |callback| -> OnAttach {
        Rc::new(move |id, buf| {
            let execute = || {
                call_fn(
                    callback.id(),
                    vec![clients::client_value(id)?, SteelVal::IntV(buf.0 as isize)],
                )
            };
            execute().map(drop).map_err(|err| err.to_string())
        })
    })?;
    let on_exit = map_callbacks(get("on_exit")?, |callback| -> OnExit {
        Rc::new(move |code, signal, id| {
            let execute = || {
                call_fn(
                    callback.id(),
                    vec![
                        code.into_steelval()?,
                        signal.into_steelval()?,
                        SteelVal::IntV(id.0 as isize),
                    ],
                )
            };
            execute().map(drop).map_err(|err| err.to_string())
        })
    })?;
    let handlers = get("handlers")?
        .map(|value| -> Result<_> {
            let SteelVal::HashMapV(map) = value else {
                return Err(invalid("handlers must be a hash table"));
            };
            map.iter()
                .map(|(key, f)| Ok((text(key)?, handler(procedure(f)?))))
                .collect()
        })
        .transpose()?;
    let commands = get("commands")?
        .map(|value| -> Result<_> {
            let SteelVal::HashMapV(map) = value else {
                return Err(invalid("commands must be a hash table"));
            };
            map.iter()
                .map(|(key, f)| {
                    let callback = procedure(f)?;
                    let call: super::super::client::Command = Rc::new(move |cmd, ctx| {
                        let execute = || {
                            call_fn(
                                callback.id(),
                                vec![to_val(cmd)?, object_to_steel(&buf::ctx_to_object(ctx))?],
                            )
                        };
                        execute().map(drop).map_err(|err| err.to_string())
                    });
                    Ok((text(key)?, call))
                })
                .collect()
        })
        .transpose()?;
    let workspace_folders = get("workspace_folders")?
        .map(sequence::<SteelVal>)
        .transpose()?
        .map(|folders| {
            folders
                .iter()
                .map(|folder| {
                    Ok(WorkspaceFolder {
                        uri: text(required(folder, "uri")?)?,
                        name: text(required(folder, "name")?)?,
                    })
                })
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?;
    let flags = get("flags")?
        .map(|value| -> Result<ClientFlags> {
            Ok(ClientFlags {
                allow_incremental_sync: field(value, "allow_incremental_sync")?
                    .map(bool::from_steelval)
                    .transpose()?,
                debounce_text_changes: field(value, "debounce_text_changes")?
                    .map(integer)
                    .transpose()?,
            })
        })
        .transpose()?;
    let reuse_client = get("reuse_client")?.map(reuse).transpose()?;
    let before_init = get("before_init")?.map(procedure).transpose()?.map(
        |callback| -> super::super::client::BeforeInit {
            Rc::new(move |params, cfg| {
                let run = || -> Result<Option<Json>> {
                    let result = call_fn(callback.id(), vec![to_val(params)?, from_config(cfg)?])?;
                    opt_data((!absent(&result)).then_some(&result))
                };
                run().map_err(|err| err.to_string())
            })
        },
    );
    let on_error = get("on_error")?.map(procedure).transpose()?.map(
        |callback| -> super::super::client::OnError {
            Rc::new(move |kind, err| {
                let run = || {
                    call_fn(
                        callback.id(),
                        vec![SteelVal::IntV(kind as isize), to_val(err)?],
                    )
                };
                run().map(drop).map_err(|err| err.to_string())
            })
        },
    );
    let get_language_id = get("get_language_id")?.map(procedure).transpose()?.map(
        |callback| -> super::super::client::GetLanguageId {
            Rc::new(move |buf, ft| {
                match call_fn(
                    callback.id(),
                    vec![SteelVal::IntV(buf.0 as isize), ft.to_owned().into()],
                )
                .and_then(|value| text(&value))
                {
                    Ok(language) => language,
                    Err(err) => {
                        crate::steel::report(&err);
                        ft.to_owned()
                    }
                }
            })
        },
    );
    Ok(ClientConfig {
        name: get("name")?.map(text).transpose()?,
        cmd: get("cmd")?
            .map(sequence::<String>)
            .transpose()?
            .map(Cmd::Argv),
        cmd_cwd: get("cmd_cwd")?.map(text).transpose()?.map(Into::into),
        cmd_env: opt_data(get("cmd_env")?)?,
        detached: field(value, "detached")?
            .filter(|value| !matches!(value, SteelVal::Void))
            .map(bool::from_steelval)
            .transpose()?,
        filetypes: get("filetypes")?.map(sequence::<String>).transpose()?,
        root_markers: get("root_markers")?.map(markers).transpose()?,
        root_dir: get("root_dir")?.map(parse_root).transpose()?,
        workspace_folders,
        workspace_required: field(value, "workspace_required")?
            .filter(|value| !matches!(value, SteelVal::Void))
            .map(bool::from_steelval)
            .transpose()?,
        settings: opt_data(get("settings")?)?,
        init_options: opt_data(get("init_options")?)?,
        capabilities: opt_data(get("capabilities")?)?,
        handlers,
        offset_encoding: get("offset_encoding")?.map(text).transpose()?,
        trace: get("trace")?.map(text).transpose()?,
        exit_timeout: field(value, "exit_timeout")?
            .filter(|value| !matches!(value, SteelVal::Void))
            .map(clients::stop_mode)
            .transpose()?,
        before_init,
        on_init,
        on_attach,
        on_exit,
        on_error,
        get_language_id,
        reuse_client,
        flags,
        commands,
        script_options: Some(steel_to_object(value)?),
    })
}

fn reuse(value: &SteelVal) -> Result<super::super::client::ReuseClient> {
    let callback = procedure(value)?;
    Ok(Rc::new(move |id, cfg, buf| {
        let execute = || {
            call_fn(
                callback.id(),
                vec![
                    clients::client_value(id)?,
                    from_config(cfg)?,
                    SteelVal::IntV(buf.0 as isize),
                ],
            )
        };
        match execute() {
            Ok(result) => !absent(&result),
            Err(err) => {
                crate::steel::report(&err);
                false
            }
        }
    }))
}

pub(super) fn from_config(cfg: &ClientConfig) -> Result<SteelVal> {
    let mut fields = match &cfg.script_options {
        Some(Object::Dict(fields)) => fields.clone(),
        _ => Vec::new(),
    };
    let mut replace = |key: &str, value| {
        fields.retain(|(field, _)| field != key);
        if let Some(value) = value {
            fields.push((key.to_owned(), value));
        }
    };
    replace(
        "name",
        cfg.name.as_ref().map(|name| Object::Str(name.clone())),
    );
    match &cfg.root_dir {
        Some(RootDir::Path(path)) => replace("root_dir", Some(Object::Str(path.clone()))),
        None => replace("root_dir", None),
        Some(RootDir::Fn(_)) => {}
    }
    if let Some(settings) = &cfg.settings {
        replace("settings", Some(json_to_object(settings)));
    }
    if let Some(Cmd::Argv(argv)) = &cfg.cmd {
        replace(
            "cmd",
            Some(Object::Array(
                argv.iter().cloned().map(Object::Str).collect(),
            )),
        );
    }
    object_to_steel(&Object::Dict(fields))
}

pub(super) fn register(m: &mut BuiltInModule) {
    bind!(m, "lsp-config!", 2, 2, |args| {
        with_editor();
        state::config(&text(&args[0])?, &to_config(&args[1])?).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-enable!", 1, 2, |args| {
        with_editor();
        let names = if matches!(args[0], SteelVal::StringV(_)) {
            vec![text(&args[0])?]
        } else {
            sequence::<String>(&args[0])?
        };
        let enable = args
            .get(1)
            .filter(|v| !matches!(v, SteelVal::Void))
            .map(bool::from_steelval)
            .transpose()?
            .unwrap_or(true);
        state::enable(
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
            enable,
        )
        .map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-start!", 1, 2, |args| {
        with_editor();
        let cfg = to_config(&args[0])?;
        let opts = value(args, 1).unwrap_or(&SteelVal::Void);
        let opts = StartOpts {
            bufnr: field(opts, "bufnr")?.map(buf_nr).transpose()?,
            reuse_client: field(opts, "reuse_client")?.map(reuse).transpose()?,
            no_attach: matches!(field(opts, "attach")?, Some(SteelVal::BoolV(false))),
            silent: matches!(field(opts, "silent")?, Some(SteelVal::BoolV(true))),
            root_markers: field(opts, "_root_markers")?.map(markers).transpose()?,
        };
        Ok(state::start(&cfg, &opts)
            .map_or(SteelVal::BoolV(false), |id| SteelVal::IntV(id.0 as isize)))
    });
    bind!(m, "lsp-get-configs", 0, 1, |args| {
        with_editor();
        let opts = value(args, 0).unwrap_or(&SteelVal::Void);
        let filter = ConfigFilter {
            enabled: field(opts, "enabled")?
                .map(bool::from_steelval)
                .transpose()?,
            filetype: field(opts, "filetype")?.map(text).transpose()?,
        };
        let result = state::get_configs(&filter)
            .iter()
            .map(from_config)
            .collect::<Result<Vec<_>>>()?;
        Ok(SteelVal::ListV(result.into_iter().collect()))
    });
}
