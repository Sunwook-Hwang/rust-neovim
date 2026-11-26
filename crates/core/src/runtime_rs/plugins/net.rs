//! Remote file (`http://`, `https://`) runtime plugin (`plugin/net.lua` + `vim/net.lua`).

use super::{AutocmdSpec, HostValue, PluginHost};

pub(crate) const LOADED_VAR: &str = "loaded_nvim_net_plugin";
pub(crate) const AUGROUP: &str = "nvim.net.remotefile";
pub(crate) const URL_PATTERNS: &[&str] = &["http://*", "https://*"];

/// Archive container kinds supported when opening remote archive URLs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArchiveKind {
    Tar,
    Zip,
}

const ARCHIVE_PATTERNS: &[(&str, ArchiveKind)] = &[
    (".tar.gz", ArchiveKind::Tar),
    (".tar.bz2", ArchiveKind::Tar),
    (".tar.xz", ArchiveKind::Tar),
    (".txz", ArchiveKind::Tar),
    (".tar", ArchiveKind::Tar),
    (".zip", ArchiveKind::Zip),
];

/// Strips query (`?...`) and fragment (`#...`) suffixes from a URL.
pub(crate) fn url_path(url: &str) -> &str {
    let end = url.find(['?', '#']).unwrap_or(url.len());
    &url[..end]
}

/// Detects whether a URL points to a supported tar or zip archive after
/// stripping any query string or fragment.
pub(crate) fn archive_type(url: &str) -> Option<ArchiveKind> {
    let path = url_path(url);
    for &(suffix, kind) in ARCHIVE_PATTERNS {
        if path.ends_with(suffix) {
            return Some(kind);
        }
    }
    None
}

/// Options for building a `curl` command matching `vim.net.request`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CurlOptions {
    pub verbose: bool,
    pub retry: Option<u32>,
    pub outpath: Option<String>,
    pub outbuf: Option<i64>,
}

/// Builds the argument vector (without the leading `"curl"` executable name)
/// for fetching `url` with `opts`, matching `lua/vim/net.lua`.
pub(crate) fn build_curl_args(url: &str, opts: &CurlOptions) -> Vec<String> {
    let retry = opts.retry.unwrap_or(3);
    let mut args = Vec::new();
    if opts.verbose {
        args.push("--verbose".to_string());
    } else {
        args.push("--silent".to_string());
        args.push("--show-error".to_string());
        args.push("--fail".to_string());
    }
    args.push("--location".to_string());
    args.push("--retry".to_string());
    args.push(retry.to_string());

    if let Some(outpath) = &opts.outpath {
        args.push("--output".to_string());
        args.push(outpath.clone());
    }
    args.push(url.to_string());
    args
}

/// Registers the `nvim.net.remotefile` augroup and `BufReadCmd`/`FileReadCmd`
/// autocmds unless `g:loaded_nvim_net_plugin` is already set.
pub(crate) fn register<H: PluginHost>(host: &mut H) -> bool {
    if host.get_global_var(LOADED_VAR).is_some() {
        return false;
    }
    host.set_global_var(LOADED_VAR, HostValue::Bool(true));

    host.create_augroup(AUGROUP, true);
    let patterns: Vec<String> = URL_PATTERNS.iter().map(|p| (*p).to_string()).collect();

    host.create_autocmd(AutocmdSpec {
        group: AUGROUP.to_string(),
        events: vec!["BufReadCmd".to_string()],
        patterns: patterns.clone(),
        buffer: None,
        nested: false,
        once: false,
        desc: Some("Edit remote files (:edit https://example.com)".to_string()),
        callback_id: "net.buf_read_cmd".to_string(),
    });

    host.create_autocmd(AutocmdSpec {
        group: AUGROUP.to_string(),
        events: vec!["FileReadCmd".to_string()],
        patterns,
        buffer: None,
        nested: false,
        once: false,
        desc: Some("Read remote files (:read https://example.com)".to_string()),
        callback_id: "net.file_read_cmd".to_string(),
    });

    true
}

#[cfg(test)]
mod tests {
    use super::super::test_support::MockPluginHost;
    use super::*;

    #[test]
    fn register_respects_guard_and_creates_autocmds() {
        let mut host = MockPluginHost::default();
        assert!(register(&mut host));
        assert_eq!(host.get_global_var(LOADED_VAR), Some(HostValue::Bool(true)));
        assert_eq!(host.augroups, vec![(AUGROUP.to_string(), true)]);
        assert_eq!(host.autocmds.len(), 2);
        assert_eq!(host.autocmds[0].events, vec!["BufReadCmd"]);
        assert_eq!(host.autocmds[1].events, vec!["FileReadCmd"]);
        assert_eq!(host.autocmds[0].patterns, vec!["http://*", "https://*"]);

        assert!(!register(&mut host));
        assert_eq!(host.autocmds.len(), 2);
    }

    #[test]
    fn archive_type_detects_all_formats_and_strips_query_and_fragment() {
        assert_eq!(
            archive_type("https://example.com/a.tar.gz?token=1#top"),
            Some(ArchiveKind::Tar)
        );
        assert_eq!(
            archive_type("https://example.com/a.tar.bz2"),
            Some(ArchiveKind::Tar)
        );
        assert_eq!(
            archive_type("https://example.com/a.tar.xz#section"),
            Some(ArchiveKind::Tar)
        );
        assert_eq!(
            archive_type("https://example.com/a.txz?dl=1"),
            Some(ArchiveKind::Tar)
        );
        assert_eq!(
            archive_type("http://example.com/a.tar"),
            Some(ArchiveKind::Tar)
        );
        assert_eq!(
            archive_type("https://example.com/archive.zip?raw=true#frag"),
            Some(ArchiveKind::Zip)
        );
        assert_eq!(archive_type("https://example.com/readme.md"), None);
        assert_eq!(archive_type("https://example.com/page?file=a.zip"), None);
    }

    #[test]
    fn build_curl_args_matches_defaults_and_options() {
        let default_args = build_curl_args("https://example.com/file", &CurlOptions::default());
        assert_eq!(
            default_args,
            vec![
                "--silent",
                "--show-error",
                "--fail",
                "--location",
                "--retry",
                "3",
                "https://example.com/file",
            ]
        );

        let verbose_args = build_curl_args(
            "https://example.com/a.zip",
            &CurlOptions {
                verbose: true,
                retry: Some(5),
                outpath: Some("/tmp/out.zip".to_string()),
                outbuf: None,
            },
        );
        assert_eq!(
            verbose_args,
            vec![
                "--verbose",
                "--location",
                "--retry",
                "5",
                "--output",
                "/tmp/out.zip",
                "https://example.com/a.zip",
            ]
        );
    }
}
