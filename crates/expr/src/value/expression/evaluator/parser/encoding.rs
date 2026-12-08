//! Shared iterative traversal and format output preserve Native encoding contracts.
use super::*;
pub use crate::value::expr_types::Event;
use crate::viml_vec::{self as viml, Vector};
type Stack = Vector<ConversionValue, 8>;
enum OutputSink<'a> {
    GArray(&'a mut GArray),
    Packer(&'a mut PackerBuffer),
    Api(*mut c_void),
}

struct Walker<'a, const FORMAT: i32> {
    specials: bool,
    types: *const *const List,
    output: OutputSink<'a>,
    label: *const u8,
    stack: *mut Stack,
    copy_id: i32,
}
impl<'a, const FORMAT: i32> Walker<'a, FORMAT> {
    fn event(&mut self, event: Event) -> bool {
        self.output_event(&event)
    }
    fn simple(&mut self, kind: i32, value: *mut Value) -> bool {
        if FORMAT == 3 {
            match kind {
                0 => self.pack_check(),
                1 => self.packed(&[0xc0]),
                14 => self.pack_count(0, false),
                18 => self.pack_count(0, true),
                16 | 17 | 20..=22 => {}
                _ => return self.event(Event::new(kind, value)),
            }
            return true;
        }
        if FORMAT == 4 {
            if kind == 0 {
                return true;
            }
            if matches!(kind, 16 | 17 | 20..=22) {
                let OutputSink::Api(output) = self.output else {
                    unreachable!();
                };
                // SAFETY: `output` is a valid API output sink for the lifetime of `Walker<4>`.
                return unsafe {
                    crate::upcalls_l6_api::reovim_upcall_l6a_output_control(output, kind)
                };
            }
        }
        self.event(Event::new(kind, value))
    }
    fn sized(&mut self, kind: i32, value: *mut Value, length: usize) -> bool {
        if FORMAT == 3 && matches!(kind, 15 | 19) {
            self.pack_count(length, kind == 19);
            return true;
        }
        let mut event = Event::new(kind, value);
        event.length = length;
        self.event(event)
    }
    fn numeric(&mut self, kind: i32, value: *mut Value, number: i64) -> bool {
        // one() already performs the pack-capacity check. Integer output
        // has no error/frame callback and needs no general Event payload.
        if FORMAT == 3 {
            match kind {
                2 => self.packed(&[0xc2 | u8::from(number != 0)]),
                3 => self.pack_integer(number),
                _ => {
                    let mut event = Event::new(kind, value);
                    event.number = number;
                    return self.event(event);
                }
            }
            return true;
        }
        if FORMAT == 4 && matches!(kind, 2..=4) {
            let OutputSink::Api(output) = self.output else {
                unreachable!();
            };
            // SAFETY: `output` is a valid API output sink for the lifetime of `Walker<4>`.
            return unsafe {
                crate::upcalls_l6_api::reovim_upcall_l6a_output_numeric(output, kind, number)
            };
        }
        let mut event = Event::new(kind, value);
        event.number = number;
        self.event(event)
    }
    fn text(&mut self, kind: i32, value: *mut Value, slice: &[u8]) -> bool {
        if FORMAT == 3 && matches!(kind, 6 | 7) {
            self.pack_string_slice(slice, kind == 7);
            return true;
        }
        let (bytes, length) = if slice.is_empty() {
            (ptr::null(), 0)
        } else {
            (slice.as_ptr(), slice.len())
        };
        if FORMAT == 4 && matches!(kind, 6 | 7) {
            let OutputSink::Api(output) = self.output else {
                unreachable!();
            };
            // SAFETY: `output` is valid for `Walker<4>` and `bytes` has `length` bytes.
            return unsafe {
                crate::upcalls_l6_api::reovim_upcall_l6a_output_text(output, bytes, length)
            };
        }
        let mut event = Event::new(kind, value);
        event.bytes = bytes;
        event.length = length;
        self.event(event)
    }
    fn push(&self, value: ConversionValue) {
        // SAFETY: `self.stack` is a valid `Stack` owned by `walk` for the lifetime of `Walker`.
        unsafe { viml::push(self.stack, value) }
    }
    // Native NOTDONE=2, successful recursion=1, failure=0.
    fn reference(&mut self, container: *const c_void, id: &mut i32, kind: i32) -> i32 {
        if *id == self.copy_id {
            let mut event = Event::new(23, ptr::null_mut());
            event.container = container;
            event.container_kind = kind;
            i32::from(self.event(event))
        } else {
            *id = self.copy_id;
            2
        }
    }
    fn list(&mut self, value: *mut Value, list: *mut List, kind: i32) -> bool {
        // SAFETY: `list` is either null or a live Vimscript `List` owned by the walked `Value`.
        unsafe {
            if list.is_null() {
                return self.simple(if kind == 2 { 18 } else { 14 }, value);
            }
            let saved = (*list).copy_id;
            match self.reference(list.cast(), &mut (*list).copy_id, kind) {
                0 => return false,
                1 => return true,
                _ => {}
            }
            if !self.sized(
                if kind == 2 { 19 } else { 15 },
                value,
                list_len(list) as usize,
            ) {
                return false;
            }
            let mut item = (*list).first;
            if FORMAT == 4 && kind == 1 {
                // Consume leaf prefixes once, without traversal frames or Events.
                // Keep the last child pending so the ordinary recursive walker
                // can resume its between/end protocol at the first non-leaf.
                while !item.is_null()
                    && crate::upcalls_l6_api::reovim_upcall_l6a_direct_leaf(ptr::addr_of!(
                        (*item).value
                    ))
                {
                    let next = (*item).next;
                    if next.is_null()
                        || !crate::upcalls_l6_api::reovim_upcall_l6a_direct_leaf(ptr::addr_of!(
                            (*next).value
                        ))
                    {
                        let OutputSink::Api(output) = self.output else {
                            unreachable!();
                        };
                        crate::upcalls_l6_api::reovim_upcall_l6a_output_leaf(
                            output,
                            ptr::addr_of!((*item).value),
                        );
                        item = next;
                        if item.is_null() {
                            (*list).copy_id = saved;
                            return self.simple(17, value);
                        }
                        break;
                    }
                    let OutputSink::Api(output) = self.output else {
                        unreachable!();
                    };
                    crate::upcalls_l6_api::reovim_upcall_l6a_output_list_leaf(
                        output,
                        ptr::addr_of!((*item).value),
                    );
                    item = next;
                }
            }
            if FORMAT == 3 && kind == 1 {
                // Leaf prefixes cannot create traversal frames. Keep the same
                // per-value refill checks and recursion marker lifetime.
                while !item.is_null()
                    && matches!(
                        (*item).value.kind,
                        NUMBER | FLOAT | BOOL | SPECIAL | STRING | BLOB
                    )
                {
                    let next = (*item).next;
                    if !self.one(&mut (*item).value) {
                        return false;
                    }
                    item = next;
                }
                if item.is_null() {
                    (*list).copy_id = saved;
                    return true;
                }
            }
            self.push(ConversionValue {
                kind,
                value,
                copy_id: saved,
                data: ConversionPayload {
                    list: ConversionList { list, item },
                },
            });
            true
        }
    }
    fn dict(&mut self, value: *mut Value, location: *mut *mut Dict) -> bool {
        // SAFETY: `location` points to a non-null live `Dict` slot in the walked `Value` or `Partial`.
        unsafe {
            let dict = *location;
            let saved = (*dict).copy_id;
            match self.reference(dict.cast(), &mut (*dict).copy_id, 0) {
                0 => return false,
                1 => return true,
                _ => {}
            }
            if !self.sized(19, value, (*dict).table.used) {
                return false;
            }
            self.push(ConversionValue {
                kind: 0,
                value,
                copy_id: saved,
                data: ConversionPayload {
                    dict: ConversionDict {
                        dict,
                        location,
                        slot: (*dict).table.array,
                        todo: (*dict).table.used,
                    },
                },
            });
            true
        }
    }
    // Malformed special representations fall back to ordinary dictionary output.
    fn special(&mut self, value: &mut Value) -> Option<bool> {
        // SAFETY: `value` has `DICT` kind with a non-null `data.dict` pointer.
        unsafe {
            let dict = value.data.dict;
            if !self.specials || (*dict).table.used != 2 {
                return None;
            }
            let dict_ref = crate::value::DictRef::from_raw(dict)?;
            let ty = dict_ref.find_value(b"_TYPE")?;
            if ty.kind() != LIST {
                return None;
            }
            let data = dict_ref.find_value(b"_VAL")?;
            let ty_list = (*ty.as_ptr()).data.list.cast_const();
            let types = self.types;
            let kind = (0..8).find(|&i| ty_list == *types.add(i));
            if !self.simple(0, value) {
                return Some(false);
            }
            let kind = kind?;
            let data = data.as_ptr();
            Some(match kind {
                0 => self.simple(1, value),
                1 => {
                    if (*data).kind != NUMBER {
                        return None;
                    }
                    self.numeric(2, value, (*data).data.number)
                }
                2 => {
                    if (*data).kind != LIST || list_len((*data).data.list) != 4 {
                        return None;
                    }
                    let mut item = (*(*data).data.list).first;
                    let mut numbers = [0i64; 4];
                    for number in &mut numbers {
                        if (*item).value.kind != NUMBER {
                            return None;
                        }
                        *number = (*item).value.data.number;
                        item = (*item).next;
                    }
                    let (positive, unsigned) = decode_msgpack_int_parts(numbers)?;
                    if positive {
                        let mut event = Event::new(4, value);
                        event.unsigned_number = unsigned;
                        self.event(event)
                    } else {
                        self.numeric(3, value, unsigned.wrapping_neg() as i64)
                    }
                }
                3 => {
                    if (*data).kind != FLOAT {
                        return None;
                    }
                    let mut event = Event::new(5, value);
                    event.floating = (*data).data.float;
                    self.event(event)
                }
                4 | 7 => {
                    let (list, extension) = if kind == 4 {
                        if (*data).kind != LIST {
                            return None;
                        }
                        ((*data).data.list, 0)
                    } else {
                        if (*data).kind != LIST || list_len((*data).data.list) != 2 {
                            return None;
                        }
                        let list = (*data).data.list;
                        let first = (*list).first;
                        let last = (*list).last;
                        if (*first).value.kind != NUMBER
                            || !(-128..=127).contains(&(*first).value.data.number)
                            || (*last).value.kind != LIST
                        {
                            return None;
                        }
                        ((*last).value.data.list, (*first).value.data.number)
                    };
                    let mut length = 0;
                    let mut buffer = ptr::null_mut();
                    if !reovim_encode_vim_list_to_buf(list, &mut length, &mut buffer) {
                        return None;
                    }
                    let mut event = Event::new(if kind == 4 { 7 } else { 8 }, value);
                    event.bytes = buffer;
                    event.length = length;
                    event.number = extension;
                    let ok = self.event(event);
                    // Conversion owns this buffer regardless of the output result.
                    crate::allocation::xfree(buffer.cast());
                    ok
                }
                5 => {
                    if (*data).kind != LIST {
                        return None;
                    }
                    self.list(value, (*data).data.list, 1)
                }
                6 => {
                    if (*data).kind != LIST {
                        return None;
                    }
                    let list = (*data).data.list;
                    if list_len(list) == 0 {
                        return Some(self.simple(18, value));
                    }
                    let mut item = (*list).first;
                    while !item.is_null() {
                        if (*item).value.kind != LIST || list_len((*item).value.data.list) != 2 {
                            return None;
                        }
                        item = (*item).next;
                    }
                    self.list(value, list, 2)
                }
                _ => unreachable!(),
            })
        }
    }
    fn one(&mut self, value: &mut Value) -> bool {
        let value_ptr = core::ptr::from_mut(value);
        if !self.simple(0, value_ptr) {
            return false;
        }
        if let Some(snapshot) = value.scalar_snapshot() {
            match snapshot {
                crate::value::ScalarSnapshot::Number(n) => return self.numeric(3, value_ptr, n),
                crate::value::ScalarSnapshot::Float(f) => {
                    let mut event = Event::new(5, value_ptr);
                    event.floating = f;
                    return self.event(event);
                }
                crate::value::ScalarSnapshot::Bool(small) => {
                    return match small {
                        0 => self.numeric(2, value_ptr, 0),
                        1 => self.numeric(2, value_ptr, 1),
                        _ => true,
                    };
                }
                crate::value::ScalarSnapshot::Special(small) => {
                    return if small == 0 {
                        self.simple(1, value_ptr)
                    } else {
                        true
                    };
                }
                crate::value::ScalarSnapshot::Unknown => return self.simple(25, value_ptr),
                crate::value::ScalarSnapshot::NullContainer(_) => {}
            }
        }
        // SAFETY: `value` is a live non-scalar `Value`; union reads are gated by `value.kind`.
        unsafe {
            match value.kind {
                STRING => {
                    let text = value.data.string;
                    let slice = if text.is_null() {
                        &[]
                    } else {
                        core::slice::from_raw_parts(text, garray::string_len(text))
                    };
                    self.text(6, value_ptr, slice)
                }
                BLOB => {
                    let blob = value.data.blob;
                    let mut event = Event::new(9, value_ptr);
                    event.container = blob.cast();
                    event.length = blob_len(blob) as usize;
                    self.event(event)
                }
                FUNC | PARTIAL => {
                    let partial = value.data.pointer.cast::<Partial>();
                    let name = if value.kind == FUNC {
                        value.data.string
                    } else if partial.is_null() {
                        ptr::null_mut()
                    } else {
                        reovim_partial_name(partial)
                    };
                    let mut event = Event::new(10, value_ptr);
                    event.bytes = name;
                    if value.kind == PARTIAL
                        && !name.is_null()
                        && !partial.is_null()
                        && (*partial).name.is_null()
                        && (*name).is_ascii_uppercase()
                    {
                        event.prefix = c"g:".as_ptr().cast();
                    }
                    if !self.event(event) {
                        return false;
                    }
                    if FORMAT == 4 {
                        return true;
                    }
                    if value.kind == FUNC {
                        self.numeric(11, value_ptr, 0)
                            && self.numeric(12, value_ptr, -1)
                            && self.simple(13, value_ptr)
                    } else {
                        self.push(ConversionValue {
                            kind: 3,
                            value: value_ptr,
                            copy_id: self.copy_id.wrapping_sub(1),
                            data: ConversionPayload {
                                partial: ConversionPartial {
                                    stage: 0,
                                    partial: value.data.pointer.cast(),
                                },
                            },
                        });
                        true
                    }
                }
                LIST => {
                    let list = value.data.list;
                    if list_len(list) == 0 {
                        self.simple(14, value_ptr)
                    } else {
                        self.list(value_ptr, list, 1)
                    }
                }
                DICT => {
                    let location = ptr::addr_of_mut!(value.data.dict);
                    if dict_len(*location) == 0 {
                        self.simple(18, value_ptr)
                    } else if let Some(ok) = self.special(value) {
                        ok
                    } else {
                        self.dict(value_ptr, location)
                    }
                }
                _ => unreachable!(),
            }
        }
    }
    fn walk(&mut self, root: &mut Value) -> bool {
        // SAFETY: `self.stack` is initialized for the lifetime of `Walker` and holds live frames.
        unsafe {
            if !self.one(root) {
                return false;
            }
            while (*self.stack).size != 0 {
                let frame_index = (*self.stack).size - 1;
                let frame = (*self.stack).items.add(frame_index);
                let value = (*frame).value;
                let leaf = match (*frame).kind {
                    0 => {
                        let data = (*frame).data.dict;
                        if data.todo == 0 {
                            (*self.stack).size -= 1;
                            (*data.dict).copy_id = (*frame).copy_id;
                            if !self.simple(22, value) {
                                return false;
                            }
                            continue;
                        }
                        if data.todo != (*data.dict).table.used && !self.simple(20, value) {
                            return false;
                        }
                        let mut slot = data.slot;
                        while (*slot).key.is_null() || (*slot).key == crate::value::host::removed()
                        {
                            slot = slot.add(1);
                        }
                        let item = dict_slot_item(slot);
                        (*frame).data.dict.todo -= 1;
                        (*frame).data.dict.slot = slot.add(1);
                        let key = dict_key(item);
                        let key_slice = core::slice::from_raw_parts(key, garray::string_len(key));
                        if !self.text(7, ptr::null_mut(), key_slice) || !self.simple(21, value) {
                            return false;
                        }
                        ptr::addr_of_mut!((*item).value)
                    }
                    1 | 2 => {
                        let data = (*frame).data.list;
                        let pairs = (*frame).kind == 2;
                        if data.item.is_null() {
                            (*self.stack).size -= 1;
                            (*data.list).copy_id = (*frame).copy_id;
                            if !self.simple(if pairs { 22 } else { 17 }, value) {
                                return false;
                            }
                            continue;
                        }
                        if data.item != (*data.list).first
                            && !self.simple(if pairs { 20 } else { 16 }, value)
                        {
                            return false;
                        }
                        if !pairs {
                            (*frame).data.list.item = (*data.item).next;
                            ptr::addr_of_mut!((*data.item).value)
                        } else {
                            let pair = (*data.item).value.data.list;
                            let key = ptr::addr_of_mut!((*(*pair).first).value);
                            if !self.simple(24, key)
                                || !self.one(&mut *key)
                                || !self.simple(21, value)
                            {
                                return false;
                            }
                            // Nested key conversion may grow the inline vector.
                            let frame = (*self.stack).items.add(frame_index);
                            (*frame).data.list.item = (*data.item).next;
                            ptr::addr_of_mut!((*(*pair).last).value)
                        }
                    }
                    3 => {
                        let data = (*frame).data.partial;
                        match data.stage {
                            0 => {
                                let argc = if data.partial.is_null() {
                                    0
                                } else {
                                    (*data.partial).argc
                                };
                                if !self.numeric(11, value, argc as i64) {
                                    return false;
                                }
                                (*frame).data.partial.stage = 1;
                                if argc > 0 {
                                    if !self.sized(15, ptr::null_mut(), argc as usize) {
                                        return false;
                                    }
                                    let argv = (*data.partial).argv;
                                    self.push(ConversionValue {
                                        kind: 4,
                                        value: ptr::null_mut(),
                                        copy_id: self.copy_id.wrapping_sub(1),
                                        data: ConversionPayload {
                                            arguments: ConversionArguments {
                                                argument: argv,
                                                argv,
                                                todo: argc as usize,
                                            },
                                        },
                                    });
                                }
                            }
                            1 => {
                                (*frame).data.partial.stage = 2;
                                let dict = if data.partial.is_null() {
                                    ptr::null_mut()
                                } else {
                                    (*data.partial).dict
                                };
                                if dict.is_null() {
                                    if !self.numeric(12, value, -1) {
                                        return false;
                                    }
                                } else {
                                    if !self.numeric(12, value, (*dict).table.used as i64) {
                                        return false;
                                    }
                                    if (*dict).table.used == 0 {
                                        if !self.simple(18, ptr::null_mut()) {
                                            return false;
                                        }
                                    } else if !self.dict(
                                        ptr::null_mut(),
                                        ptr::addr_of_mut!((*data.partial).dict),
                                    ) {
                                        return false;
                                    }
                                }
                            }
                            2 => {
                                if !self.simple(13, value) {
                                    return false;
                                }
                                (*self.stack).size -= 1;
                            }
                            _ => unreachable!(),
                        }
                        continue;
                    }
                    4 => {
                        let data = (*frame).data.arguments;
                        if data.todo == 0 {
                            (*self.stack).size -= 1;
                            if !self.simple(17, ptr::null_mut()) {
                                return false;
                            }
                            continue;
                        }
                        if data.argv != data.argument && !self.simple(16, ptr::null_mut()) {
                            return false;
                        }
                        (*frame).data.arguments.argument = data.argument.add(1);
                        (*frame).data.arguments.todo -= 1;
                        data.argument
                    }
                    _ => unreachable!(),
                };
                if !self.one(&mut *leaf) {
                    return false;
                }
            }
            true
        }
    }
}
/// Dispatches recursive value encoding for Vimscript/JSON/msgpack (`format` 0..=3).
///
/// # Safety
/// `types`, `output`, `root`, and `label` must satisfy the format-specific `walk` contract.
pub(super) unsafe fn encode_walk(
    specials: bool,
    types: *const *const List,
    format: i32,
    output: *mut c_void,
    root: *mut Value,
    label: *const u8,
) -> i32 {
    // SAFETY: Caller supplies valid `types`, sink `output`, live `root`, and C string `label`.
    unsafe {
        match format {
            0 => walk::<0>(specials, types, output, root, label),
            1 => walk::<1>(specials, types, output, root, label),
            2 => walk::<2>(specials, types, output, root, label),
            3 => walk::<3>(specials, types, output, root, label),
            _ => unreachable!(),
        }
    }
}
unsafe fn walk<const FORMAT: i32>(
    specials: bool,
    types: *const *const List,
    output: *mut c_void,
    root: *mut Value,
    label: *const u8,
) -> i32 {
    // SAFETY: `stack_buf` is 8-byte aligned and sized for `Stack`; `viml::initialize`/`destroy` manage its lifecycle.
    unsafe {
        const STACK_WORDS: usize =
            core::mem::size_of::<Stack>().div_ceil(core::mem::size_of::<usize>());
        const _: () = assert!(core::mem::align_of::<Stack>() <= core::mem::align_of::<usize>());
        let mut storage = [0usize; STACK_WORDS];
        let stack = storage.as_mut_ptr().cast::<Stack>();
        viml::initialize(stack);
        let output = match FORMAT {
            0..=2 => OutputSink::GArray(&mut *output.cast()),
            3 => OutputSink::Packer(&mut *output.cast()),
            4 => OutputSink::Api(output),
            _ => unreachable!(),
        };
        let mut walker = Walker::<FORMAT> {
            specials,
            types,
            output,
            label,
            stack,
            copy_id: reovim_get_copyID(),
        };
        let result = walker.walk(&mut *root);
        viml::destroy(stack);
        i32::from(result)
    }
}

impl<'a, const FORMAT: i32> Walker<'a, FORMAT> {
    fn frame(&self) -> EvaluatorFrame {
        EvaluatorFrame {
            expression: ExpressionFrame {
                variables: [
                    std::cell::Cell::new(ptr::null_mut()),
                    std::cell::Cell::new(ptr::null_mut()),
                ],
            },
        }
    }
    fn write(&mut self, bytes: &[u8]) {
        let OutputSink::GArray(ref mut array) = self.output else {
            unreachable!();
        };
        append_garray(array, bytes);
    }
    fn decimal(&mut self, number: u64, negative: bool) {
        let mut buf = [0u8; 21];
        let len = format_decimal_bytes(number, negative, &mut buf).len();
        let start = buf.len() - len;
        self.write(&buf[start..]);
    }
    fn error(&self, message: &'static core::ffi::CStr) -> bool {
        crate::value::expression::safe_tv::emit_error(message);
        false
    }
    fn quoted_slice(&mut self, bytes: &[u8]) {
        write_vim_quoted_bytes(bytes, |chunk| self.write(chunk));
    }
    fn pack_check(&mut self) {
        let OutputSink::Packer(ref mut p) = self.output else {
            unreachable!();
        };
        // SAFETY: `p` is a valid `PackerBuffer` for `Walker<3>`.
        unsafe {
            let p: *mut PackerBuffer = &mut **p;
            if (*p).end.offset_from((*p).position) < 18 {
                ((*p).flush)(p);
            }
        }
    }
    fn packed(&mut self, bytes: &[u8]) {
        let OutputSink::Packer(ref mut p) = self.output else {
            unreachable!();
        };
        // SAFETY: `p` is a valid `PackerBuffer` with reserved capacity for `bytes`.
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), p.position, bytes.len());
            p.position = p.position.add(bytes.len());
        }
    }
    fn pack_raw_slice(&mut self, bytes: &[u8]) {
        let length = bytes.len();
        {
            let OutputSink::Packer(ref mut p) = self.output else {
                unreachable!();
            };
            // SAFETY: `p` is a valid `PackerBuffer` for `Walker<3>` and `bytes` is a valid slice.
            unsafe {
                let p: *mut PackerBuffer = &mut **p;
                if length > (*p).end.offset_from((*p).position) as usize {
                    crate::event::packer::reserve_owned_raw(p.cast(), length);
                }
                let mut offset = 0;
                while offset < length {
                    let remaining = (*p).end.offset_from((*p).position) as usize;
                    let n = (length - offset).min(remaining);
                    ptr::copy_nonoverlapping(bytes.as_ptr().add(offset), (*p).position, n);
                    (*p).position = (*p).position.add(n);
                    offset += n;
                    if offset < length {
                        ((*p).flush)(p);
                    }
                }
            }
        }
        self.pack_check();
    }
    fn pack_uint(&mut self, number: u64) {
        let (buf, len) = encode_msgpack_uint(number);
        self.packed(&buf[..len]);
    }
    fn pack_integer(&mut self, number: i64) {
        let (buf, len) = encode_msgpack_int(number);
        self.packed(&buf[..len]);
    }
    fn pack_count(&mut self, count: usize, map: bool) {
        let (buf, len) = encode_msgpack_count(count, map);
        self.packed(&buf[..len]);
    }
    fn pack_string_slice(&mut self, bytes: &[u8], string: bool) {
        let (buf, len) = encode_msgpack_str_header(bytes.len(), string);
        self.packed(&buf[..len]);
        self.pack_raw_slice(bytes);
    }
    fn output_event(&mut self, event: &Event) -> bool {
        // SAFETY: `Walker` owns valid `output`/`stack` sinks and `event` fields match its active tag.
        unsafe {
            if FORMAT == 4 {
                let OutputSink::Api(output) = self.output else {
                    unreachable!();
                };
                return crate::upcalls_l6_api::reovim_upcall_l6a_output(output, event);
            }
            let format = FORMAT;
            let frame = self.frame();
            let failed_function = if format == 3 {
                c"E5004: Error while dumping %s, %s: attempt to dump function reference"
            } else {
                c"E474: Error while dumping %s, %s: attempt to dump function reference"
            };
            if format == 3 {
                match event.kind {
                    0 => self.pack_check(),
                    1 => self.packed(&[0xc0]),
                    2 => self.packed(&[0xc2 | u8::from(event.number != 0)]),
                    3 => self.pack_integer(event.number),
                    4 => self.pack_uint(event.unsigned_number),
                    5 => {
                        self.packed(&[0xcb]);
                        self.packed(&event.floating.to_bits().to_be_bytes());
                    }
                    6 | 7 => {
                        let slice = if event.bytes.is_null() || event.length == 0 {
                            &[]
                        } else {
                            core::slice::from_raw_parts(event.bytes, event.length)
                        };
                        self.pack_string_slice(slice, event.kind == 7);
                    }
                    8 => {
                        let len = event.length;
                        let (hdr, hdr_len) = encode_msgpack_ext_header(len, event.number as i8);
                        self.packed(&hdr[..hdr_len]);
                        let ext_slice = if event.bytes.is_null() || len == 0 {
                            &[]
                        } else {
                            core::slice::from_raw_parts(event.bytes, len)
                        };
                        self.pack_raw_slice(ext_slice);
                    }
                    9 => {
                        let blob = event.container.cast::<Blob>();
                        let slice = if blob.is_null()
                            || (*blob).array.data.is_null()
                            || event.length == 0
                        {
                            &[]
                        } else {
                            core::slice::from_raw_parts((*blob).array.data, event.length)
                        };
                        self.pack_string_slice(slice, false);
                    }
                    10 => {
                        return conv_error(
                            &frame,
                            failed_function.as_ptr().cast(),
                            self.stack.cast(),
                            self.label,
                        ) != 0;
                    }
                    14 | 15 => self.pack_count(event.length, false),
                    18 | 19 => self.pack_count(event.length, true),
                    23 => {
                        return conv_error(
                            &frame,
                            c"E5005: Unable to dump %s: container references itself in %s"
                                .as_ptr()
                                .cast(),
                            self.stack.cast(),
                            self.label,
                        ) != 0;
                    }
                    25 => {
                        crate::value::expression::safe_tv::emit_internal_error(
                            c"_typval_encode_msgpack_convert_one_value()",
                        );
                        return false;
                    }
                    _ => {}
                }
                return true;
            }
            match event.kind {
                0 => {}
                1 => self.write(if format == 2 { b"null" } else { b"v:null" }),
                2 => self.write(if format == 2 {
                    if event.number != 0 { b"true" } else { b"false" }
                } else if event.number != 0 {
                    b"v:true"
                } else {
                    b"v:false"
                }),
                3 => self.decimal(event.number.unsigned_abs(), event.number < 0),
                4 => self.decimal(event.unsigned_number, false),
                5 => {
                    let number = event.floating;
                    if !number.is_finite() {
                        if format == 2 {
                            return self.error(if number.is_nan() {
                                c"E474: Unable to represent NaN value in JSON"
                            } else {
                                c"E474: Unable to represent infinity in JSON"
                            });
                        }
                        if number.is_nan() {
                            self.write(b"str2float('nan')");
                        } else {
                            if number.is_sign_negative() {
                                self.write(b"-");
                            }
                            self.write(b"str2float('inf')");
                        }
                    } else {
                        let mut buf = [0u8; 65];
                        (crate::value::typval_retired::reovim_value_format_float)(
                            buf.as_mut_ptr(),
                            number,
                        );
                        let formatted_len = garray::string_len(buf.as_ptr());
                        self.write(&buf[..formatted_len]);
                    }
                }
                6 | 7 => {
                    if format == 2 {
                        let OutputSink::GArray(ref mut array) = self.output else {
                            unreachable!();
                        };
                        if convert_to_json_string(&frame, *array, event.bytes, event.length) == 0 {
                            return false;
                        }
                    } else {
                        let slice = if event.bytes.is_null() || event.length == 0 {
                            &[]
                        } else {
                            core::slice::from_raw_parts(event.bytes, event.length)
                        };
                        self.quoted_slice(slice);
                    }
                }
                8 => {
                    if format == 2 {
                        return self.error(c"E474: Unable to convert EXT string to JSON");
                    }
                }
                9 => {
                    let blob = event.container.cast::<Blob>();
                    let slice =
                        if blob.is_null() || (*blob).array.data.is_null() || event.length == 0 {
                            &[]
                        } else {
                            core::slice::from_raw_parts((*blob).array.data, event.length)
                        };
                    format_blob_text(slice, format == 2, |chunk| self.write(chunk));
                }
                10 => {
                    if format == 2 {
                        return conv_error(
                            &frame,
                            failed_function.as_ptr().cast(),
                            self.stack.cast(),
                            self.label,
                        ) != 0;
                    }
                    if event.bytes.is_null() {
                        crate::value::expression::safe_tv::emit_internal_error(
                            c"string(): NULL function name",
                        );
                        self.write(b"function(NULL");
                    } else {
                        let prefix_len = garray::string_len(event.prefix);
                        let prefix_slice = if prefix_len == 0 {
                            &[]
                        } else {
                            core::slice::from_raw_parts(event.prefix, prefix_len)
                        };
                        let name_len = garray::string_len(event.bytes);
                        let name_slice = if name_len == 0 {
                            &[]
                        } else {
                            core::slice::from_raw_parts(event.bytes, name_len)
                        };
                        self.write(b"function('");
                        self.write(prefix_slice);
                        write_vim_quoted_inner(name_slice, |chunk| self.write(chunk));
                        self.write(b"'");
                    }
                }
                11 => {
                    if event.number != 0 {
                        self.write(b", ");
                    }
                }
                12 => {
                    if event.number != -1 {
                        self.write(b", ");
                    }
                }
                13 => self.write(b")"),
                14 => self.write(b"[]"),
                15 => self.write(b"["),
                16 | 20 => self.write(b", "),
                17 => self.write(b"]"),
                18 => self.write(b"{}"),
                19 => self.write(b"{"),
                21 => self.write(b": "),
                22 => self.write(b"}"),
                23 => {
                    if format != 1 && !retired::did_echo_string_emsg_get() {
                        retired::did_echo_string_emsg_set(true);
                        self.error(c"E724: unable to correctly dump variable with self-referencing container");
                    }
                    if format != 2 {
                        let stack_entries =
                            core::slice::from_raw_parts((*self.stack).items, (*self.stack).size);
                        let backref = stack_entries
                            .iter()
                            .position(|entry| {
                                entry.kind == event.container_kind
                                    && (if entry.kind == 0 {
                                        entry.data.dict.dict.cast_const().cast()
                                    } else {
                                        entry.data.list.list.cast_const().cast()
                                    }) == event.container
                            })
                            .unwrap_or(stack_entries.len());
                        self.write(if format == 0 {
                            b"{E724@"
                        } else if event.container_kind == 0 {
                            b"{...@"
                        } else {
                            b"[...@"
                        });
                        self.decimal(backref as u64, false);
                        self.write(if format == 1 && event.container_kind != 0 {
                            b"]"
                        } else {
                            b"}"
                        });
                    }
                }
                24 => {
                    if format == 2 && !encode_check_json_key(&frame, event.value) {
                        return self.error(c"E474: Invalid key in special dictionary");
                    }
                }
                25 => {
                    crate::value::expression::safe_tv::emit_internal_error(match format {
                        0 => c"_typval_encode_string_convert_one_value()",
                        1 => c"_typval_encode_echo_convert_one_value()",
                        _ => c"_typval_encode_json_convert_one_value()",
                    });
                    return false;
                }
                _ => unreachable!(),
            }
            true
        }
    }
}

pub(in super::super) unsafe fn encode(
    _e: &EvaluatorFrame,
    output: *mut c_void,
    root: *mut Value,
    label: *const u8,
    format: i32,
) -> i32 {
    // SAFETY: Caller supplies valid sink `output` for `format` (`GArray` or `Packer`), live `root`, and C string `label`.
    unsafe {
        encode_walk(
            format >= 2,
            retired::eval_msgpack_type_lists.get().cast(),
            format,
            output,
            root,
            label,
        )
    }
}

/// API Object output uses ordinary dictionaries and consumes funcrefs atomically.
///
/// # Safety
/// `output` must be a valid API output sink and `root` must point to a live `Value`.
pub unsafe fn encode_api_objects(output: *mut c_void, root: *mut Value) -> i32 {
    // SAFETY: Caller supplies a valid API sink `output` and live `root` `Value`.
    unsafe {
        walk::<4>(
            false,
            ptr::null(),
            output,
            root,
            c"vim_to_object argument".as_ptr().cast(),
        )
    }
}

/// Formats an unsigned integer (with optional leading `-`) into `buf`, returning the used slice.
fn format_decimal_bytes(mut number: u64, negative: bool, buf: &mut [u8; 21]) -> &[u8] {
    let mut index = buf.len();
    loop {
        index -= 1;
        buf[index] = b'0' + (number % 10) as u8;
        number /= 10;
        if number == 0 {
            break;
        }
    }
    if negative {
        index -= 1;
        buf[index] = b'-';
    }
    &buf[index..]
}

/// Emits the inner escaped body of a Vimscript single-quoted string (`'` doubled) without outer quotes.
fn write_vim_quoted_inner(bytes: &[u8], mut sink: impl FnMut(&[u8])) {
    let mut start = 0;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\'' {
            sink(&bytes[start..=i]);
            sink(b"'");
            start = i + 1;
        }
    }
    sink(&bytes[start..]);
}

/// Emits a Vimscript single-quoted string (`'` doubled) in slices to `sink`.
fn write_vim_quoted_bytes(bytes: &[u8], mut sink: impl FnMut(&[u8])) {
    sink(b"'");
    write_vim_quoted_inner(bytes, &mut sink);
    sink(b"'");
}

/// Decodes a 4-element msgpack special integer tuple `[sign, hi, mid, lo]` into `(is_positive, mag)`.
fn decode_msgpack_int_parts(numbers: [i64; 4]) -> Option<(bool, u64)> {
    if numbers[0] == 0 || numbers[1..].iter().any(|&n| n < 0) {
        return None;
    }
    let unsigned = ((numbers[1] as u64) << 62) | ((numbers[2] as u64) << 31) | (numbers[3] as u64);
    Some((numbers[0] > 0, unsigned))
}

/// Formats a blob slice as JSON (`[b0, b1, ...]`) or Vimscript (`0zAABBCCDD.EEFF`) in chunks.
fn format_blob_text(bytes: &[u8], is_json: bool, mut sink: impl FnMut(&[u8])) {
    let mut chunk = [0u8; 256];
    let mut used = 0;
    sink(if is_json { b"[" } else { b"0z" });
    for (i, &byte) in bytes.iter().enumerate() {
        if used > chunk.len() - 5 {
            sink(&chunk[..used]);
            used = 0;
        }
        if is_json {
            if i != 0 {
                chunk[used..used + 2].copy_from_slice(b", ");
                used += 2;
            }
            if byte >= 100 {
                chunk[used] = b'0' + byte / 100;
                used += 1;
            }
            if byte >= 10 {
                chunk[used] = b'0' + byte / 10 % 10;
                used += 1;
            }
            chunk[used] = b'0' + byte % 10;
            used += 1;
        } else {
            if i != 0 && i % 4 == 0 {
                chunk[used] = b'.';
                used += 1;
            }
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            chunk[used] = HEX[(byte >> 4) as usize];
            chunk[used + 1] = HEX[(byte & 15) as usize];
            used += 2;
        }
    }
    sink(&chunk[..used]);
    if is_json {
        sink(b"]");
    }
}

#[inline]
fn encode_msgpack_ext_header(length: usize, ext_type: i8) -> ([u8; 6], usize) {
    let mut buf = [0u8; 6];
    let n = if length == 1 {
        buf[0] = 0xd4;
        1
    } else if length == 2 {
        buf[0] = 0xd5;
        1
    } else if length <= 0xff {
        buf[0] = 0xc7;
        1
    } else if length < 0xffff {
        buf[0] = 0xc8;
        buf[1..3].copy_from_slice(&(length as u16).to_be_bytes());
        3
    } else if length < 0xffff_ffff {
        buf[0] = 0xc9;
        buf[1..5].copy_from_slice(&(length as u32).to_be_bytes());
        5
    } else {
        std::process::abort();
    };
    buf[n] = ext_type as u8;
    (buf, n + 1)
}

#[inline]
fn encode_msgpack_uint(number: u64) -> ([u8; 9], usize) {
    let mut buf = [0u8; 9];
    if number > 0x0fff_ffff {
        buf[0] = 0xcf;
        buf[1..9].copy_from_slice(&number.to_be_bytes());
        (buf, 9)
    } else if number > 0xffff {
        buf[0] = 0xce;
        buf[1..5].copy_from_slice(&(number as u32).to_be_bytes());
        (buf, 5)
    } else if number > 0xff {
        buf[0] = 0xcd;
        buf[1..3].copy_from_slice(&(number as u16).to_be_bytes());
        (buf, 3)
    } else if number > 0x7f {
        buf[0] = 0xcc;
        buf[1] = number as u8;
        (buf, 2)
    } else {
        buf[0] = number as u8;
        (buf, 1)
    }
}

#[inline]
fn encode_msgpack_int(number: i64) -> ([u8; 9], usize) {
    if number >= 0 {
        return encode_msgpack_uint(number as u64);
    }
    let mut buf = [0u8; 9];
    if number < -0x8000_0000 {
        buf[0] = 0xd3;
        buf[1..9].copy_from_slice(&number.to_be_bytes());
        (buf, 9)
    } else if number < -0x8000 {
        buf[0] = 0xd2;
        buf[1..5].copy_from_slice(&(number as i32).to_be_bytes());
        (buf, 5)
    } else if number < -0x80 {
        buf[0] = 0xd1;
        buf[1..3].copy_from_slice(&(number as i16).to_be_bytes());
        (buf, 3)
    } else if number < -0x20 {
        buf[0] = 0xd0;
        buf[1] = number as u8;
        (buf, 2)
    } else {
        buf[0] = number as u8;
        (buf, 1)
    }
}

#[inline]
fn encode_msgpack_count(count: usize, map: bool) -> ([u8; 5], usize) {
    let mut buf = [0u8; 5];
    let count = count as u32;
    if count < 16 {
        buf[0] = (if map { 0x80 } else { 0x90 }) | count as u8;
        (buf, 1)
    } else if count < 0x10000 {
        buf[0] = if map { 0xde } else { 0xdc };
        buf[1..3].copy_from_slice(&(count as u16).to_be_bytes());
        (buf, 3)
    } else {
        buf[0] = if map { 0xdf } else { 0xdd };
        buf[1..5].copy_from_slice(&count.to_be_bytes());
        (buf, 5)
    }
}

#[inline]
fn encode_msgpack_str_header(length: usize, string: bool) -> ([u8; 5], usize) {
    let mut buf = [0u8; 5];
    if string && length < 32 {
        buf[0] = 0xa0 | length as u8;
        (buf, 1)
    } else if length < 0xff {
        buf[0] = if string { 0xd9 } else { 0xc4 };
        buf[1] = length as u8;
        (buf, 2)
    } else if length < 0xffff {
        buf[0] = if string { 0xda } else { 0xc5 };
        buf[1..3].copy_from_slice(&(length as u16).to_be_bytes());
        (buf, 3)
    } else if length < 0xffff_ffff {
        buf[0] = if string { 0xdb } else { 0xc6 };
        buf[1..5].copy_from_slice(&(length as u32).to_be_bytes());
        (buf, 5)
    } else {
        std::process::abort();
    }
}

pub mod retired;

#[cfg(test)]
mod msgpack_header_tests {
    use super::*;

    #[test]
    fn encodes_msgpack_int_boundaries() {
        let (b, n) = encode_msgpack_int(0);
        assert_eq!(&b[..n], &[0x00]);
        let (b, n) = encode_msgpack_int(0x7f);
        assert_eq!(&b[..n], &[0x7f]);
        let (b, n) = encode_msgpack_int(0x80);
        assert_eq!(&b[..n], &[0xcc, 0x80]);
        let (b, n) = encode_msgpack_int(0x100);
        assert_eq!(&b[..n], &[0xcd, 0x01, 0x00]);
        let (b, n) = encode_msgpack_int(0x1_0000);
        assert_eq!(&b[..n], &[0xce, 0x00, 0x01, 0x00, 0x00]);
        let (b, n) = encode_msgpack_int(0x1000_0000);
        assert_eq!(&b[..n], &[0xcf, 0, 0, 0, 0, 0x10, 0, 0, 0]);
        let (b, n) = encode_msgpack_int(-1);
        assert_eq!(&b[..n], &[0xff]);
        let (b, n) = encode_msgpack_int(-32);
        assert_eq!(&b[..n], &[0xe0]);
        let (b, n) = encode_msgpack_int(-33);
        assert_eq!(&b[..n], &[0xd0, 0xdf]);
        let (b, n) = encode_msgpack_int(-129);
        assert_eq!(&b[..n], &[0xd1, 0xff, 0x7f]);
    }

    #[test]
    fn encodes_msgpack_count_and_str_headers() {
        let (b, n) = encode_msgpack_count(5, false);
        assert_eq!(&b[..n], &[0x95]);
        let (b, n) = encode_msgpack_count(5, true);
        assert_eq!(&b[..n], &[0x85]);
        let (b, n) = encode_msgpack_count(16, false);
        assert_eq!(&b[..n], &[0xdc, 0x00, 0x10]);
        let (b, n) = encode_msgpack_str_header(3, true);
        assert_eq!(&b[..n], &[0xa3]);
        let (b, n) = encode_msgpack_str_header(3, false);
        assert_eq!(&b[..n], &[0xc4, 0x03]);
        let (b, n) = encode_msgpack_str_header(300, true);
        assert_eq!(&b[..n], &[0xda, 0x01, 0x2c]);
    }

    #[test]
    fn formats_decimal_and_vim_quoted_bytes() {
        let mut buf = [0u8; 21];
        assert_eq!(format_decimal_bytes(0, false, &mut buf), b"0");
        assert_eq!(format_decimal_bytes(42, false, &mut buf), b"42");
        assert_eq!(format_decimal_bytes(42, true, &mut buf), b"-42");
        assert_eq!(
            format_decimal_bytes(u64::MAX, false, &mut buf),
            b"18446744073709551615"
        );

        let mut out = Vec::new();
        write_vim_quoted_bytes(b"a'b''c", |chunk| out.extend_from_slice(chunk));
        assert_eq!(out, b"'a''b''''c'");

        out.clear();
        write_vim_quoted_bytes(b"", |chunk| out.extend_from_slice(chunk));
        assert_eq!(out, b"''");

        out.clear();
        write_vim_quoted_inner(b"g:a'b", |chunk| out.extend_from_slice(chunk));
        assert_eq!(out, b"g:a''b");
    }

    #[test]
    fn decodes_msgpack_int_parts_and_ext_headers() {
        assert_eq!(decode_msgpack_int_parts([0, 0, 0, 1]), None);
        assert_eq!(decode_msgpack_int_parts([1, -1, 0, 0]), None);
        assert_eq!(decode_msgpack_int_parts([1, 0, 0, 42]), Some((true, 42)));
        assert_eq!(
            decode_msgpack_int_parts([-1, 0, 1, 5]),
            Some((false, (1 << 31) | 5))
        );

        let (b, n) = encode_msgpack_ext_header(1, -5);
        assert_eq!(&b[..n], &[0xd4, (-5i8) as u8]);
        let (b, n) = encode_msgpack_ext_header(2, 7);
        assert_eq!(&b[..n], &[0xd5, 7]);
        let (b, n) = encode_msgpack_ext_header(300, 3);
        assert_eq!(&b[..n], &[0xc8, 0x01, 0x2c, 3]);
    }

    #[test]
    fn formats_blob_text_in_vim_and_json_modes() {
        let mut out = Vec::new();
        format_blob_text(&[0x01, 0x23, 0x45, 0x67, 0x89], false, |c| {
            out.extend_from_slice(c)
        });
        assert_eq!(out, b"0z01234567.89");

        out.clear();
        format_blob_text(&[1, 25, 255], true, |c| out.extend_from_slice(c));
        assert_eq!(out, b"[1, 25, 255]");
    }
}
