//! What rvim keeps about the work of an agent on a project: the comments of the user (`comments`) and the
//! restore points (`restore`).
//!
//! No state of the editor is used here, so that any thread and `rvim --comments` can do the work. The caller
//! gives a [`Context`], which was taken in the main thread.
#![forbid(unsafe_code)]

mod comments;
mod context;
mod git;
mod project;
mod records;
mod restore;
#[cfg(test)]
mod testing;
mod value;

pub use comments::cli::run as comments_command;
pub use context::Context;
pub use value::Value;

/// Does the work of `op`. Every function of the Lua modules `vim.rvim.comments` and `vim.rvim.restore` comes here.
pub fn call(context: &Context, op: &str, args: &Value) -> Result<Value, String> {
    match op {
        "comments.list" => comments::list(context, args),
        "comments.change" => comments::change(context, args),
        "comments.find" => comments::find(context, args),
        "comments.locate" => comments::locate(context, args),
        "restore.record" => restore::record(context, args),
        "restore.list" => restore::list(context, args),
        "restore.changes" => restore::changes(context, args),
        "restore.read" => restore::read(context, args),
        "restore.restore" => restore::restore(context, args),
        _ => Err(format!("no such operation: {op}")),
    }
}
