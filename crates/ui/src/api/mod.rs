//! Public API contracts share the canonical Object/value and allocator owners.
pub mod buffer;
mod builder;
pub mod command;
pub mod converter;
pub mod dispatch;
pub mod dispatch_retired;
pub mod extmark;
pub mod helpers;
pub mod keyset;
pub mod native_call;
pub mod options;
mod parsed_expression;
pub(crate) mod variables;
pub mod vim;
pub mod win_config;
pub mod window;

pub mod autocmd;

pub mod ui;

pub mod events;

pub mod vimscript;

pub mod deprecated;

pub mod incoming;

#[cfg(feature = "selftest")]
pub mod selftest;
pub mod upcall_exports;

pub mod keydict_masks {
    include!(concat!(env!("OUT_DIR"), "/keydict_masks.rs"));
}

#[cfg(test)]
mod keydict_masks_tests {
    use super::{dispatch_retired, keydict_masks, keyset::KeyDict};

    /// What opening `key` in an empty struct leaves in its record of given keys.
    fn opened<K: KeyDict + Default>(key: &[u8], given: fn(&K) -> u64) -> u64 {
        let mut options = K::default();
        assert!(options.open(key).is_some(), "no key {key:?}");
        given(&options)
    }

    #[test]
    fn generated_keydict_masks_match_the_opened_keys() {
        let option_cases: &[(&[u8], u64)] = &[
            (b"buf", keydict_masks::option::BIT_BUF),
            (b"win", keydict_masks::option::BIT_WIN),
            (b"scope", keydict_masks::option::BIT_SCOPE),
            (b"filetype", keydict_masks::option::BIT_FILETYPE),
        ];
        for &(name, mask) in option_cases {
            assert_eq!(
                mask,
                opened::<dispatch_retired::KeyDict_option>(name, |k| k.is_set__option_)
            );
        }

        let keymap_cases: &[(&[u8], u64)] = &[
            (b"desc", keydict_masks::keymap::BIT_DESC),
            (b"expr", keydict_masks::keymap::BIT_EXPR),
            (b"script", keydict_masks::keymap::BIT_SCRIPT),
            (b"silent", keydict_masks::keymap::BIT_SILENT),
            (b"unique", keydict_masks::keymap::BIT_UNIQUE),
            (b"nowait", keydict_masks::keymap::BIT_NOWAIT),
            (b"noremap", keydict_masks::keymap::BIT_NOREMAP),
            (b"callback", keydict_masks::keymap::BIT_CALLBACK),
            (
                b"replace_keycodes",
                keydict_masks::keymap::BIT_REPLACE_KEYCODES,
            ),
        ];
        for &(name, mask) in keymap_cases {
            assert_eq!(
                mask,
                opened::<dispatch_retired::KeyDict_keymap>(name, |k| k.is_set__keymap_)
            );
        }

        assert_eq!(
            keydict_masks::create_augroup::BIT_CLEAR,
            opened::<dispatch_retired::KeyDict_create_augroup>(b"clear", |k| k
                .is_set__create_augroup_)
        );
        assert_eq!(
            keydict_masks::cmd_mods_filter::BIT_PATTERN,
            opened::<dispatch_retired::KeyDict_cmd_mods_filter>(b"pattern", |k| k
                .is_set__cmd_mods_filter_)
        );
        assert_eq!(
            keydict_masks::win_config::BIT__CMDLINE_OFFSET,
            opened::<dispatch_retired::KeyDict_win_config>(b"_cmdline_offset", |k| k
                .is_set__win_config_)
        );
        assert_eq!(
            keydict_masks::set_extmark::BIT__SUBPRIORITY,
            opened::<dispatch_retired::KeyDict_set_extmark>(b"_subpriority", |k| k
                .is_set__set_extmark_)
        );
        assert_eq!(
            keydict_masks::user_command::BIT_REGISTER,
            opened::<dispatch_retired::KeyDict_user_command>(b"register", |k| k
                .is_set__user_command_)
        );
        assert_eq!(
            keydict_masks::cmd::BIT_NEXTCMD,
            opened::<dispatch_retired::KeyDict_cmd>(b"nextcmd", |k| k.is_set__cmd_)
        );
        assert_eq!(
            keydict_masks::cmd_mods::BIT_SPLIT,
            opened::<dispatch_retired::KeyDict_cmd_mods>(b"split", |k| k.is_set__cmd_mods_)
        );
    }
}
