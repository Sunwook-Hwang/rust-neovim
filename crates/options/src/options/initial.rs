//! Environment-derived option defaults retain Native allocation ownership.
use super::*;

// Batch 24 z2: former `InitialHost` scalar fields, initialized in `option_retired.rs`.
/// `kOptHelplang`
pub(crate) const HELP_INDEX: i32 = ids::K_OPT_HELPLANG;
/// `kOptShell`
pub(crate) const SHELL_INDEX: i32 = ids::K_OPT_SHELL;
/// `kOptBackupskip`
pub(crate) const BACKUP_INDEX: i32 = ids::K_OPT_BACKUPSKIP;
/// `kOptCdpath`
pub(crate) const CDPATH_INDEX: i32 = ids::K_OPT_CDPATH;
/// 1: UNIX, 2: BACKSLASH_IN_FILENAME, 4: MSWIN.
pub(crate) const PATH_FLAGS: u32 = reovim_base::paths::HOST_PATH_FLAGS;
const SEPARATOR: &[u8] = if cfg!(windows) { b"\\" } else { b"/" };
const TEMPORARY: Option<&[u8]> = if cfg!(target_os = "macos") {
    Some(b"/private/tmp")
} else if cfg!(unix) {
    Some(b"/tmp")
} else {
    None
};
fn shell_contains(needle: &[u8]) -> bool {
    let shell = reovim_base::option_values::SHELL.read();
    crate::paths::native::path_tail_slice(shell.to_bytes())
        .windows(needle.len())
        .any(|part| part == needle)
}
pub extern "C" fn reovim_csh_like_shell() -> i32 {
    i32::from(shell_contains(b"csh"))
}
pub extern "C" fn reovim_fish_like_shell() -> bool {
    shell_contains(b"fish")
}
pub extern "C" fn reovim_did_set_shellslash() -> *const u8 {
    // buf_adjust / alist_adjust / scripts_adjust (BACKSLASH_IN_FILENAME) were `NULL` host
    // entries: Windows is not built, so this is never reached (as before).
    unreachable!("shellslash is only active on BACKSLASH_IN_FILENAME targets")
}
/// `set_helplang_default()`: the language of a locale as the default of 'helplang'.
pub fn reovim_set_helplang_default(language: Option<&CStr>) {
    if !lifecycle::reovim_option_was_set(HELP_INDEX)
        && let Some(code) = language.and_then(|text| parse::normalize_helplang(text.to_bytes()))
    {
        reovim_base::option_values::HELPLANG.set(&code);
    }
}
/// `set_init_default_shell()`: $SHELL as the default of 'shell', in quotes when it has a space.
pub fn reovim_set_init_default_shell() {
    let Some(source) = crate::environment::access::getenv_bytes(c"SHELL") else {
        return;
    };
    let text = if source.contains(&b' ') {
        [b"\"", source.as_slice(), b"\""].concat()
    } else {
        source
    };
    lifecycle::change_option_default(SHELL_INDEX, DefaultValue::Text(OptionText::copy_of(&text)));
}
/// `set_init_default_cdpath()`: $CDPATH as the default of 'cdpath'.
pub fn reovim_set_init_default_cdpath() {
    let Some(source) = crate::environment::vim_getenv(c"CDPATH") else {
        return;
    };
    let mut text = Vec::with_capacity(source.len() + 1);
    text.push(b',');
    for &character in &source {
        if crate::paths::reovim_path_list_separator(character as i32, PATH_FLAGS) {
            text.push(b',');
        } else {
            if matches!(character, b' ' | b',') {
                text.push(b'\\');
            }
            text.push(character);
        }
    }
    lifecycle::change_option_default(CDPATH_INDEX, DefaultValue::Text(OptionText::copy_of(&text)));
}
pub extern "C" fn reovim_set_init_default_backupskip() {
    let mut output = vec![0u8];
    let mut item = Vec::new();
    for index in 0..4 {
        let temporary = index == 0;
        let value = if temporary {
            TEMPORARY.map(<[u8]>::to_vec)
        } else {
            crate::environment::vim_getenv([c"TMPDIR", c"TEMP", c"TMP"][index - 1])
        };
        if let Some(source) = value.as_deref().filter(|value| !value.is_empty()) {
            let trailing = !temporary && crate::paths::ends_with_separator(source, PATH_FLAGS);
            item.clear();
            item.reserve(source.len() + 3);
            item.extend_from_slice(source);
            if !trailing {
                item.extend_from_slice(SEPARATOR);
            }
            item.push(b'*');
            let length = item.len();
            item.push(0);
            let flags = lifecycle::reovim_get_option(BACKUP_INDEX).flags();
            if parse::find_dup_item(
                &output[..output.len() - 1],
                &item[..length],
                flags & OPTION_COMMA != 0,
            )
            .is_none()
            {
                output.pop();
                if !output.is_empty() {
                    output.push(b',');
                }
                output.extend_from_slice(&item);
            }
        }
    }
    drop(item);
    if output.len() > 1 {
        lifecycle::change_option_default(
            BACKUP_INDEX,
            DefaultValue::Text(OptionText::copy_of(&output[..output.len() - 1])),
        );
    }
}
/// `set_init_2()`: expands the environment variables in the defaults of the text options.
pub fn reovim_set_init_expand_env() {
    for index in 0..super::OPTION_COUNT as i32 {
        let option = lifecycle::reovim_get_option(index);
        let flags = option.flags();
        if flags & 2 != 0 {
            continue;
        }
        let OptionVariable::Text(variable) = option.variable else {
            continue;
        };
        let value = variable.read();
        let text = if flags & (1 << 15) != 0 {
            Some(value.to_bytes().to_vec())
        } else {
            option_expand(index, None)
        };
        if let Some(text) = text {
            variable.set(&text);
            lifecycle::change_option_default(index, DefaultValue::Text(OptionText::copy_of(&text)));
        }
    }
}
/// Sets `fenc_default` from the locale's encoding, `"utf-8"` when it names none.
pub fn set_init_fenc_default() {
    let encoding = crate::value::mbyte::enc_locale_bytes().unwrap_or_else(|| b"utf-8".to_vec());
    reovim_base::editor_globals::FENC_DEFAULT.replace(std::ffi::CString::new(encoding).ok());
}
