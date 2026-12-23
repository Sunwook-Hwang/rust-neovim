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
    use super::{dispatch_retired, helpers::Key, keydict_masks};
    use core::ffi::CStr;

    fn table_mask(table: &[Key], key_name: &[u8]) -> u64 {
        for entry in table {
            if entry.name.is_null() {
                break;
            }
            // SAFETY: `entry.name` was checked non-null above, and every non-null `Key::name`
            // in the build-generated dispatch tables points to a `'static` NUL-terminated C string.
            let name = unsafe { CStr::from_ptr(entry.name.cast()).to_bytes() };
            if name == key_name {
                assert!(
                    entry.optional > 0,
                    "expected positive optional index for {:?}",
                    core::str::from_utf8(key_name)
                );
                return 1u64 << (entry.optional as u32);
            }
        }
        panic!(
            "key {:?} not found in dispatch table",
            core::str::from_utf8(key_name)
        );
    }

    #[test]
    fn generated_keydict_masks_match_dispatch_tables() {
        let option_cases: &[(&[u8], u64)] = &[
            (b"buf", keydict_masks::option::BIT_BUF),
            (b"win", keydict_masks::option::BIT_WIN),
            (b"scope", keydict_masks::option::BIT_SCOPE),
            (b"filetype", keydict_masks::option::BIT_FILETYPE),
        ];
        for &(name, mask) in option_cases {
            assert_eq!(mask, table_mask(&dispatch_retired::option_table.0, name));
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
            assert_eq!(mask, table_mask(&dispatch_retired::keymap_table.0, name));
        }

        assert_eq!(
            keydict_masks::create_augroup::BIT_CLEAR,
            table_mask(&dispatch_retired::create_augroup_table.0, b"clear")
        );
        assert_eq!(
            keydict_masks::cmd_mods_filter::BIT_PATTERN,
            table_mask(&dispatch_retired::cmd_mods_filter_table.0, b"pattern")
        );
        assert_eq!(
            keydict_masks::win_config::BIT__CMDLINE_OFFSET,
            table_mask(&dispatch_retired::win_config_table.0, b"_cmdline_offset")
        );
        assert_eq!(
            keydict_masks::set_extmark::BIT__SUBPRIORITY,
            table_mask(&dispatch_retired::set_extmark_table.0, b"_subpriority")
        );
        assert_eq!(
            keydict_masks::user_command::BIT_REGISTER,
            table_mask(&dispatch_retired::user_command_table.0, b"register")
        );
        assert_eq!(
            keydict_masks::cmd::BIT_NEXTCMD,
            table_mask(&dispatch_retired::cmd_table.0, b"nextcmd")
        );
        assert_eq!(
            keydict_masks::cmd_mods::BIT_SPLIT,
            table_mask(&dispatch_retired::cmd_mods_table.0, b"split")
        );
    }
}
