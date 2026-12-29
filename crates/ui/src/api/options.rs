//! Option APIs own validation and temporary filetype-buffer restoration together.
use super::helpers::OwnedObject;
use super::keydict_masks::option;
use super::{helpers, vim};
use crate::{
    allocation::{self, Arena},
    decoration::{ApiDict as Dict, ApiError as Error, ApiObject as Object, ApiString as String},
    options::{self, HeldValue, OptionPlace},
    script::{api_own::option_value_of, api_value::string_bytes},
    storage::memline,
    value::window::{self},
};
use core::ffi::CStr;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::live_state::{current_buffer, current_window};
use reovim_base::option_text::OptionText;
pub use reovim_state::script::keyset::KeyDict_option as Options;

fn parse_option_scope(scope: &[u8]) -> Option<i32> {
    match scope {
        b"local" => Some(2),
        b"global" => Some(1),
        _ => None,
    }
}

fn format_option_scope_mismatch(
    requested_scope: i32,
    is_global: bool,
    is_buf_local: bool,
    is_win_local: bool,
    name: &[u8],
) -> Vec<u8> {
    let mut text = Vec::with_capacity(54 + name.len());
    text.extend_from_slice(if requested_scope == 2 {
        b"'buf' cannot be passed for "
    } else {
        b"'win' cannot be passed for "
    });
    if is_global {
        text.extend_from_slice(b"global ");
    }
    if is_buf_local {
        text.extend_from_slice(b"buffer-local ");
    } else if is_win_local {
        text.extend_from_slice(b"window-local ");
    }
    text.extend_from_slice(b"option '");
    text.extend_from_slice(name);
    text.push(b'\'');
    text
}

/// `EVENT_FILETYPE`
const EVENT_FILETYPE: i32 = 58;
use super::helpers::set_error as fail;
use reovim_state::typed_refs::{BufferRef, LiveBuffer, LiveWindow, buf as buf_fields};

struct ValidatedOption<'a> {
    index: i32,
    flags: i32,
    place: OptionPlace<'a>,
    ft: Option<&'a [u8]>,
}

fn validate<'a>(o: &'a Options, name: &String, e: &mut Error) -> Option<ValidatedOption<'a>> {
    let mut flags = 0i32;
    let mut place = OptionPlace::Global;
    let mut ft = None;
    if o.has(option::BIT_SCOPE) {
        let Some(parsed) = parse_option_scope(helpers::text_bytes(&o.scope)) else {
            helpers::expect_cstr_bytes(e, c"scope", b"'local' or 'global'", None);
            return None;
        };
        flags = parsed;
    }
    if o.has(option::BIT_FILETYPE) {
        ft = helpers::text_or_null(&o.filetype);
    }
    if o.has(option::BIT_WIN) {
        place = OptionPlace::Window(helpers::find_window_live(o.win, e)?);
    }
    if o.has(option::BIT_BUF) {
        if o.has(option::BIT_SCOPE) && flags == 1 {
            fail(e, 1, b"cannot use both global 'scope' and 'buf'");
            return None;
        }
        flags = 2;
        place = OptionPlace::Buffer(helpers::find_buffer_live(o.buf, e)?);
    }
    if o.has(option::BIT_FILETYPE)
        && (o.has(option::BIT_BUF) || o.has(option::BIT_SCOPE) || o.has(option::BIT_WIN))
    {
        fail(e, 1, b"cannot use 'filetype' with 'scope', 'buf' or 'win'");
        return None;
    }
    if o.has(option::BIT_WIN) && o.has(option::BIT_BUF) {
        fail(e, 1, b"cannot use both 'buf' and 'win'");
        return None;
    }
    let name_bytes = helpers::text_bytes(name);
    let index = options::lookup::find(name_bytes);
    if index == -1 {
        let mut text = Vec::with_capacity(16 + name_bytes.len());
        text.extend_from_slice(b"Unknown option '");
        text.extend_from_slice(name_bytes);
        text.push(b'\'');
        fail(e, 1, &text);
        return None;
    }
    let scope = place.scope() as i32;
    if scope != 0 && !options::reovim_option_has_scope(index, scope) {
        let text = format_option_scope_mismatch(
            scope,
            options::reovim_option_has_scope(index, 0),
            options::reovim_option_has_scope(index, 2),
            options::reovim_option_has_scope(index, 1),
            name_bytes,
        );
        fail(e, 1, &text);
        return None;
    }
    (e.kind == -1).then_some(ValidatedOption {
        index,
        flags,
        place,
        ft,
    })
}
fn ft_buffer(
    ft: Option<&[u8]>,
    aco: &mut AutoCommandSave,
    used: &mut bool,
    e: &mut Error,
) -> Option<BufferRef> {
    *used = false;
    let ft = ft?;
    let Some(b) = window::buflist_new(
        None,
        None,
        1,
        crate::value::window::DUMMY_BUFFER_CREATION_FLAG,
    )
    .map(|b| b.raw()) else {
        fail(e, 0, b"Could not create internal buffer");
        return None;
    };
    if !memline::lifecycle::open(&mut b.as_live_mut()) {
        fail(e, 0, b"Could not load internal buffer");
        return Some(b);
    }
    let id = BufferNumber::of(b.as_live());
    crate::autocmd::context::aucmd_prepbuf(aco, b.as_live());
    *used = true;
    for (index, text) in [
        (vim::vim_hf::scratch_option_ids()[0], c"hide"),
        (vim::vim_hf::scratch_option_ids()[1], c"nofile"),
    ] {
        options::set_direct(
            index,
            options::GivenValue::Text(text),
            2,
            crate::options::NO_SCRIPT_ID,
        );
    }
    debug_assert!(memline::with_buffer_file(b.as_live(), |file| !file.is_open()) == Some(true));
    b.write(buf_fields::SWAPFILE, 0);
    b.write(buf_fields::MODELINE, 0);
    b.as_live_mut()
        .set_text(buf_fields::FILETYPE, Some(OptionText::copy_of(ft)));
    if !crate::value::window::eval_retired::reovim_window_has_event(EVENT_FILETYPE) {
        return Some(b);
    }
    let saved = helpers::try_enter();
    let did = do_filetype_autocmd(b.as_live(), true);
    helpers::try_leave(saved, e);
    if !id.is_live() {
        if e.kind == -1 {
            fail(e, 0, b"Internal buffer was deleted");
        }
        return None;
    }
    if !did && e.kind == -1 {
        fail(e, 0, b"Could not execute FileType autocommands");
    }
    Some(b)
}
fn wipe(b: BufferRef) {
    crate::value::window::eval_retired::reovim_window_block(true);
    let id = BufferNumber::of(b.as_live());
    window::close_windows(Some(b.as_live()), false);
    if id.is_live()
        && b.as_ptr() != reovim_base::live_state::current_buffer_ptr()
        && b.read(buf_fields::WINDOWS) == 0
    {
        window::wipe_buffer(id.get_mut(), false);
    }
    if id.is_live() {
        b.as_live_mut().update(buf_fields::FLAGS, |flags| {
            *flags &= !crate::value::window::DUMMY_BUFFER_FLAG;
        });
    }
    crate::value::window::eval_retired::reovim_window_block(false);
}
/// The value that the option has in a new buffer of the file type `v.ft`.
#[inline(never)]
fn filetype_value(name: &String, v: &ValidatedOption<'_>, e: &mut Error) -> OwnedObject {
    let mut aco = AutoCommandSave::default();
    let mut used = false;
    let b = ft_buffer(v.ft, &mut aco, &mut used, e);
    // The buffer for a file type is the current one now, so the place is still the global one.
    let value = (e.kind == -1).then(|| options::option_value_for(v.index, v.flags, v.place));
    if used {
        crate::autocmd::context::aucmd_restbuf(&mut aco);
    }
    if let Some(b) = b {
        wipe(b);
    }
    value.map_or_else(OwnedObject::default, |value| answer(name, value, e))
}
#[inline]
fn answer(name: &String, value: Result<HeldValue, &CStr>, e: &mut Error) -> OwnedObject {
    match value {
        Err(message) => fail(e, 0, message.to_bytes()),
        Ok(HeldValue::Unset) => {
            helpers::invalid_cstr(e, c"option", helpers::text_or_null(name), 0, true);
        }
        Ok(value) => return value.into(),
    }
    OwnedObject::default()
}
fn set(id: u64, name: String, value: Object, o: &Options, e: &mut Error) {
    let Some(mut v) = validate(o, &name, e) else {
        return;
    };
    if matches!(v.place, OptionPlace::Window(_))
        && v.flags == 0
        && options::reovim_option_has_scope(v.index, 0)
    {
        v.flags = 2;
    }
    let Some(new) = option_value_of(&value) else {
        let actual = Some(helpers::typename(value.kind));
        helpers::expect_cstr_bytes(e, c"value", b"valid option type", actual);
        return;
    };
    let saved = helpers::sctx(id);
    if let Some(message) = options::set_option_value_for(v.index, new, v.flags, v.place) {
        fail(e, 0, message.to_bytes());
    }
    reovim_base::editor_globals::CURRENT_SCRIPT.set(saved);
}
fn info(name: String, o: &Options, a: Option<&mut Arena>, e: &mut Error) -> Dict {
    let Some(v) = validate(o, &name, e) else {
        return helpers::empty_dict();
    };
    let (mut buffer, mut window) = (current_buffer(), current_window());
    match v.place {
        OptionPlace::Global => {}
        OptionPlace::Window(of) => window = Some(of),
        OptionPlace::Buffer(of) => buffer = Some(of),
    }
    named_info(&name, v.flags, buffer, window, a, e)
}
/// What the options know of `name`, with all its bytes: a NUL in it makes it a name of no option.
pub(super) fn named_info(
    name: &String,
    flags: i32,
    buffer: Option<LiveBuffer<'_>>,
    window: Option<LiveWindow<'_>>,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Dict {
    let info = options::option_info(string_bytes(name), flags, buffer, window, a);
    info.unwrap_or_else(|| {
        let name = helpers::text_or_null(name);
        helpers::invalid_cstr(e, c"option (not found)", name, 0, true);
        helpers::empty_dict()
    })
}
// `api/options.c` is not compiled under REOVIM_RUST_CORE: its API entry points live here.
use crate::autocmd::retired::do_filetype_autocmd;
use crate::value::abi_types::AutoCommandSave;
pub extern "C-unwind" fn entry_nvim_get_option_value(
    name: String,
    o: &Options,
    e: &mut Error,
) -> OwnedObject {
    let Some(v) = validate(o, &name, e) else {
        return OwnedObject::default();
    };
    if v.ft.is_some() {
        return filetype_value(&name, &v, e);
    }
    let value = options::option_value_for(v.index, v.flags, v.place);
    answer(&name, value, e)
}
pub extern "C-unwind" fn entry_nvim_set_option_value(
    id: u64,
    name: String,
    value: Object,
    o: &Options,
    e: &mut Error,
) {
    set(id, name, value, o, e)
}
pub extern "C-unwind" fn entry_nvim_get_all_options_info(
    a: Option<&mut Arena>,
    _e: &mut Error,
) -> Dict {
    options::all_option_infos(a)
}
pub extern "C-unwind" fn entry_nvim_get_option_info2(
    name: String,
    o: &Options,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Dict {
    info(name, o, a, e)
}

#[cfg(test)]
mod options_api_safe_tests {
    use super::option;
    use super::{AutoCommandSave, Options, format_option_scope_mismatch, parse_option_scope};

    #[test]
    fn parse_option_scope_and_mismatch_formatter() {
        assert_eq!(parse_option_scope(b"local"), Some(2));
        assert_eq!(parse_option_scope(b"global"), Some(1));
        assert_eq!(parse_option_scope(b"invalid"), None);

        assert_eq!(
            format_option_scope_mismatch(2, true, false, true, b"number"),
            b"'buf' cannot be passed for global window-local option 'number'"
        );
        assert_eq!(
            format_option_scope_mismatch(1, false, true, false, b"filetype"),
            b"'win' cannot be passed for buffer-local option 'filetype'"
        );

        let empty_str = crate::decoration::ApiString {
            data: core::ptr::null_mut(),
            size: 0,
        };
        let opts = Options {
            present: super::super::keydict_masks::option::BIT_BUF
                | super::super::keydict_masks::option::BIT_SCOPE,
            scope: empty_str,
            win: 0,
            buf: 1,
            filetype: empty_str,
        };
        assert!(opts.has(option::BIT_SCOPE));
        assert!(opts.has(option::BIT_BUF));
        assert!(!opts.has(option::BIT_WIN));
        assert!(!opts.has(option::BIT_FILETYPE));
    }
}
