//! Native host detection for the python3/ruby/perl/node providers in Steel mode.
//!
//! Upstream `autoload/provider/*.vim` detect their hosts through Lua
//! (`vim.provider.*.detect*`, `vim.version.lt`), and `ftplugin/python.vim` asks
//! `has('python3')` on every Python buffer. This mirrors those checks with plain
//! processes and defines the provider functions in Vimscript, so Steel mode never
//! enters Lua for providers.

use std::path::{Path, PathBuf};
use std::process::Command;

const PYTHON_CANDIDATES: [&str; 8] = [
    "python3",
    "python3.14",
    "python3.13",
    "python3.12",
    "python3.11",
    "python3.10",
    "python3.9",
    "python",
];

/// Detected host program as a Vimscript expression; `None` when no host exists.
/// `host_prog_set(var)` reports whether `g:{var}` is set to a non-empty value.
pub(crate) fn detect(provider: &[u8], host_prog_set: impl Fn(&str) -> bool) -> Option<String> {
    let user = |var: &str, expr: &str| host_prog_set(var).then(|| expr.replace("VAR", var));
    match provider {
        b"python3" => {
            user("python3_host_prog", "exepath(expand(g:VAR, v:true))").or_else(python_host)
        }
        b"ruby" => user("ruby_host_prog", "expand(g:VAR, v:true)").or_else(ruby_host),
        b"perl" => user("perl_host_prog", "exepath(g:VAR)").or_else(perl_host),
        b"node" => user("node_host_prog", "expand(g:VAR, v:true)").or_else(node_host),
        _ => None,
    }
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Vimscript that defines `provider#{name}#Call/Require`, marks the provider loaded and
/// registers its host, as `autoload/provider/{name}.vim` + `vim.provider.*` do.
pub(crate) fn define_script(provider: &[u8], prog: &str) -> Option<String> {
    let (name, clone, method, log, require_args, extra_opts, register) = match provider {
        b"python3" => (
            "python3", "legacy-python3-provider", "python_", "$NVIM_PYTHON_LOG_FILE",
            format!("[{prog}, '-c', 'import sys; sys.path = [p for p in sys.path if p != \"\"]; import neovim; neovim.start_host()']"),
            ", {'overlapped': v:true}",
            "call remote#host#RegisterClone('legacy-python3-provider', 'python3')\n\
             call remote#host#RegisterPlugin('legacy-python3-provider', 'script_host.py', [])".to_owned(),
        ),
        b"ruby" => (
            "ruby", "legacy-ruby-provider", "ruby_", "$NVIM_RUBY_LOG_FILE", format!("[{prog}]"), "",
            "call remote#host#RegisterClone('legacy-ruby-provider', 'ruby')\n\
             call remote#host#RegisterPlugin('legacy-ruby-provider', $VIMRUNTIME .. '/autoload/provider/script_host.rb', [])".to_owned(),
        ),
        b"perl" => (
            "perl", "legacy-perl-provider", "perl_", "$NVIM_PERL_LOG_FILE",
            format!("[{prog}, '-e', 'use Neovim::Ext; start_host();']"), "",
            "call remote#host#RegisterClone('legacy-perl-provider', 'perl')\n\
             call remote#host#RegisterPlugin('legacy-perl-provider', 'ScriptHost.pm', [])".to_owned(),
        ),
        b"node" => (
            "node", "node", "node_", "$NVIM_NODE_LOG_FILE",
            format!("['node'] + (empty($NVIM_NODE_HOST_DEBUG) ? [] : ['--inspect-brk']) + [{prog}]"), "",
            format!("function! provider#node#Prog() abort\nreturn {prog}\nendfunction\n\
             call remote#host#RegisterPlugin('node-provider', 'node', [])"),
        ),
        _ => return None,
    };
    Some(format!(
        "function! provider#{name}#Require(host) abort\n\
         let args = {require_args}\n\
         for plugin in remote#host#PluginsForHost(a:host.name)\n\
         call add(args, plugin.path)\n\
         endfor\n\
         return provider#Poll(args, a:host.orig_name, '{log}'{extra_opts})\n\
         endfunction\n\
         function! provider#{name}#Call(method, args) abort\n\
         let st = get(g:, '_rvi_provider_{name}', {{}})\n\
         if has_key(st, 'err')\n\
         return\n\
         endif\n\
         if !has_key(st, 'host')\n\
         try\n\
         let st.host = remote#host#Require('{clone}')\n\
         catch\n\
         let st.err = v:exception\n\
         echohl WarningMsg | echomsg v:exception | echohl None\n\
         endtry\n\
         let g:_rvi_provider_{name} = st\n\
         if has_key(st, 'err')\n\
         return\n\
         endif\n\
         endif\n\
         return call('rpcrequest', [st.host, '{method}' .. a:method] + a:args)\n\
         endfunction\n\
         let g:loaded_{name}_provider = 2\n\
         {register}\n"
    ))
}

#[cfg(unix)]
fn exepath(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

#[cfg(not(unix))]
fn exepath(_name: &str) -> Option<PathBuf> {
    None
}

/// Runs `program args`, returning `(exit code, stdout)`; `None` if it could not start or
/// `<C-c>` interrupted it. Like `system()` in Neovim the wait runs the event loop.
fn run(program: &Path, args: &[&str]) -> Option<(Option<i32>, String)> {
    let out = crate::runtime_rs::wait::command_output(Command::new(program).args(args))
        .ok()
        .flatten()?;
    Some((
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    ))
}

fn version_at_least(text: &str, min: &[u64]) -> bool {
    let parts: Vec<u64> = text
        .trim()
        .trim_start_matches('v')
        .split('.')
        .map_while(|p| p.parse().ok())
        .collect();
    if parts.is_empty() {
        return false;
    }
    let padded = |i: usize| parts.get(i).copied().unwrap_or(0);
    (0..min.len()).map(padded).cmp(min.iter().copied()).is_ge()
}

/// `vim.provider.python.detect_by_module('neovim')`.
fn python_host() -> Option<String> {
    const PROGRAM: &str = "import sys, importlib.util;\
sys.path = [p for p in sys.path if p != \"\"];\
sys.stdout.write(str(sys.version_info[0]) + \".\" + str(sys.version_info[1]));\
sys.exit(2 * int(importlib.util.find_spec(\"neovim\") is None))";
    if exepath("pynvim-python").is_some() {
        return Some(quote("pynvim-python"));
    }
    PYTHON_CANDIDATES
        .iter()
        .find(|exe| {
            exepath(exe).is_some_and(|path| {
                matches!(run(&path, &["-W", "ignore", "-c", PROGRAM]),
                Some((Some(0), version)) if version_at_least(&version, &[3, 9]))
            })
        })
        .map(|exe| quote(exe))
}

/// `vim.provider.ruby.detect()`.
fn ruby_host() -> Option<String> {
    let host = exepath("neovim-ruby-host")?;
    matches!(run(&host, &[]), Some((Some(0), _))).then(|| quote(&host.to_string_lossy()))
}

/// `vim.provider.perl.detect()`.
fn perl_host() -> Option<String> {
    let perl = exepath("perl")?;
    let ok = |args: &[&str]| matches!(run(&perl, args), Some((Some(0), _)));
    (ok(&["-e", "use v5.22"]) && ok(&["-W", "-MNeovim::Ext", "-e", ""]))
        .then(|| quote(&perl.to_string_lossy()))
}

/// `provider#node#Detect()`.
fn node_host() -> Option<String> {
    let node = exepath("node")?;
    match run(&node, &["-v"]) {
        Some((Some(0), v)) if v.starts_with('v') && version_at_least(&v, &[6, 0, 0]) => {}
        _ => return None,
    }
    let global_root = |manager: &str, args: &[&str], entry: &str| -> Option<String> {
        let bin = exepath(manager)?;
        let Some((Some(0), out)) = run(&bin, args) else {
            return None;
        };
        let path = format!("{}{entry}", out.lines().collect::<String>());
        Path::new(&path).is_file().then_some(path)
    };
    let yarn_default = || -> Option<String> {
        exepath("yarn")?;
        let path = Path::new(&std::env::var_os("HOME")?)
            .join(".config/yarn/global//node_modules/neovim/bin/cli.js");
        path.is_file().then(|| path.to_string_lossy().into_owned())
    };
    global_root(
        "npm",
        &["--loglevel", "silent", "root", "-g"],
        "/neovim/bin/cli.js",
    )
    .or_else(yarn_default)
    .or_else(|| {
        global_root(
            "yarn",
            &["global", "dir"],
            "/node_modules/neovim/bin/cli.js",
        )
    })
    .or_else(|| {
        global_root(
            "pnpm",
            &["--loglevel", "silent", "root", "-g"],
            "/neovim/bin/cli.js",
        )
    })
    .map(|p| quote(&p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare_matches_vim_version_lt() {
        assert!(version_at_least("3.12", &[3, 9]));
        assert!(version_at_least("3.9", &[3, 9]));
        assert!(!version_at_least("3.8", &[3, 9]));
        assert!(version_at_least("v18.19.0\n", &[6, 0, 0]));
        assert!(!version_at_least("v5.12.0", &[6, 0, 0]));
        assert!(!version_at_least("", &[6, 0, 0]));
    }

    #[test]
    fn host_prog_variable_becomes_expression() {
        assert_eq!(
            detect(b"python3", |_| true).as_deref(),
            Some("exepath(expand(g:python3_host_prog, v:true))")
        );
        assert_eq!(detect(b"clipboard", |_| true), None);
        assert_eq!(quote("it's"), "'it''s'");
    }
}
