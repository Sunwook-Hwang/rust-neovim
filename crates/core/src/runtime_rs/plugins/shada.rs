//! ShaDa runtime plugin (`runtime/plugin/shada.lua` replacement).

use super::{AutocmdSpec, HostValue, PluginHost};

pub(crate) const LOADED_VAR: &str = "loaded_shada_plugin";
pub(crate) const AUGROUP: &str = "nvim.shada";
pub(crate) const PATTERNS: &[&str] = &["*.shada", "*.shada.tmp.[a-z]"];

/// Rejects `++opt` (`v:cmdarg`) on ShaDa file autocmds, matching upstream `shada.lua`.
pub(crate) fn reject_cmdarg(cmdarg: &str) -> Result<(), &'static str> {
    if !cmdarg.is_empty() {
        return Err("++opt not supported");
    }
    Ok(())
}

/// Registers the `nvim.shada` augroup and its 5 autocmds unless
/// `g:loaded_shada_plugin` is already truthy.
pub(crate) fn register<H: PluginHost>(host: &mut H) -> bool {
    if host
        .get_global_var(LOADED_VAR)
        .is_some_and(|v| v.is_truthy())
    {
        return false;
    }
    host.set_global_var(LOADED_VAR, HostValue::Int(1));

    host.create_augroup(AUGROUP, true);

    let patterns: Vec<String> = PATTERNS.iter().map(|p| (*p).to_string()).collect();
    let specs: [(&[&str], &str); 5] = [
        (&["BufReadCmd"], "shada.buf_read_cmd"),
        (&["FileReadCmd"], "shada.file_read_cmd"),
        (&["BufWriteCmd"], "shada.buf_write_cmd"),
        (
            &["FileWriteCmd", "FileAppendCmd"],
            "shada.file_write_append_cmd",
        ),
        (&["SourceCmd"], "shada.source_cmd"),
    ];

    for (events, callback_id) in specs {
        host.create_autocmd(AutocmdSpec {
            group: AUGROUP.to_string(),
            events: events.iter().map(|e| (*e).to_string()).collect(),
            patterns: patterns.clone(),
            buffer: None,
            nested: false,
            once: false,
            desc: None,
            callback_id: callback_id.to_string(),
        });
    }

    true
}

#[cfg(test)]
mod tests {
    use super::super::test_support::MockPluginHost;
    use super::*;

    #[test]
    fn register_sets_guard_and_five_autocmds() {
        let mut host = MockPluginHost::default();
        assert!(register(&mut host));
        assert_eq!(host.get_global_var(LOADED_VAR), Some(HostValue::Int(1)));
        assert_eq!(host.augroups, vec![("nvim.shada".to_string(), true)]);
        assert_eq!(host.autocmds.len(), 5);

        let event_sets: Vec<Vec<&str>> = host
            .autocmds
            .iter()
            .map(|ac| ac.events.iter().map(String::as_str).collect())
            .collect();
        assert_eq!(
            event_sets,
            vec![
                vec!["BufReadCmd"],
                vec!["FileReadCmd"],
                vec!["BufWriteCmd"],
                vec!["FileWriteCmd", "FileAppendCmd"],
                vec!["SourceCmd"],
            ]
        );
        for ac in &host.autocmds {
            assert_eq!(ac.group, AUGROUP);
            assert_eq!(ac.patterns, vec!["*.shada", "*.shada.tmp.[a-z]"]);
        }
    }

    #[test]
    fn register_skips_when_already_loaded() {
        let mut host = MockPluginHost::default();
        host.set_global_var(LOADED_VAR, HostValue::Int(1));
        assert!(!register(&mut host));
        assert!(host.augroups.is_empty());
        assert!(host.autocmds.is_empty());
    }

    #[test]
    fn reject_cmdarg_errors_on_non_empty() {
        assert_eq!(reject_cmdarg(""), Ok(()));
        assert_eq!(reject_cmdarg("++enc=utf-8"), Err("++opt not supported"));
    }
}
