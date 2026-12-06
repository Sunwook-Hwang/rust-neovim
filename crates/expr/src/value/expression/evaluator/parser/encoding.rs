//! Shared iterative traversal and format output preserve Native encoding contracts.
use super::*;
pub use crate::value::expr_types::Event;
use crate::viml_vec::{self as viml, Vector};
use core::mem::MaybeUninit;
type Stack = Vector<ConversionValue, 8>;
struct Walker<'a, const FORMAT: i32> {
    evaluator: *const EvaluatorHost,
    specials: bool,
    types: *const *const List,
    values: &'a ValueHost,
    output: *mut c_void,
    label: *const u8,
    stack: *mut Stack,
    copy_id: i32,
}
impl<const FORMAT: i32> Walker<'_, FORMAT> {
    unsafe fn event(&self, event: Event) -> bool {
        unsafe { self.output_event(&event) }
    }
    unsafe fn simple(&self, kind: i32, value: *mut Value) -> bool {
        unsafe {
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
                    return crate::upcalls_l6_api::reovim_upcall_l6a_output_control(
                        self.output,
                        kind,
                    );
                }
            }
            self.event(Event::new(kind, value))
        }
    }
    unsafe fn sized(&self, kind: i32, value: *mut Value, length: usize) -> bool {
        unsafe {
            if FORMAT == 3 && matches!(kind, 15 | 19) {
                self.pack_count(length, kind == 19);
                return true;
            }
            let mut event = Event::new(kind, value);
            event.length = length;
            self.event(event)
        }
    }
    unsafe fn numeric(&self, kind: i32, value: *mut Value, number: i64) -> bool {
        unsafe {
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
                return crate::upcalls_l6_api::reovim_upcall_l6a_output_numeric(
                    self.output,
                    kind,
                    number,
                );
            }
            let mut event = Event::new(kind, value);
            event.number = number;
            self.event(event)
        }
    }
    unsafe fn text(&self, kind: i32, value: *mut Value, bytes: *const u8, length: usize) -> bool {
        unsafe {
            if FORMAT == 3 && matches!(kind, 6 | 7) {
                self.pack_string(bytes, length, kind == 7);
                return true;
            }
            if FORMAT == 4 && matches!(kind, 6 | 7) {
                return crate::upcalls_l6_api::reovim_upcall_l6a_output_text(
                    self.output,
                    bytes,
                    length,
                );
            }
            let mut event = Event::new(kind, value);
            event.bytes = bytes;
            event.length = length;
            self.event(event)
        }
    }
    unsafe fn push(&self, value: ConversionValue) {
        unsafe { viml::push(self.stack, value) }
    }
    // Native NOTDONE=2, successful recursion=1, failure=0.
    unsafe fn reference(&self, container: *const c_void, id: *mut i32, kind: i32) -> i32 {
        unsafe {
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
    }
    unsafe fn list(&self, value: *mut Value, list: *mut List, kind: i32) -> bool {
        unsafe {
            if list.is_null() {
                return self.simple(if kind == 2 { 18 } else { 14 }, value);
            }
            let saved = (*list).copy_id;
            match self.reference(list.cast(), ptr::addr_of_mut!((*list).copy_id), kind) {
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
                        crate::upcalls_l6_api::reovim_upcall_l6a_output_leaf(
                            self.output,
                            ptr::addr_of!((*item).value),
                        );
                        item = next;
                        if item.is_null() {
                            (*list).copy_id = saved;
                            return self.simple(17, value);
                        }
                        break;
                    }
                    crate::upcalls_l6_api::reovim_upcall_l6a_output_list_leaf(
                        self.output,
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
                    if !self.one(ptr::addr_of_mut!((*item).value)) {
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
    unsafe fn dict(&self, value: *mut Value, location: *mut *mut Dict) -> bool {
        unsafe {
            let dict = *location;
            let saved = (*dict).copy_id;
            match self.reference(dict.cast(), ptr::addr_of_mut!((*dict).copy_id), 0) {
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
    unsafe fn special(&self, value: *mut Value) -> Option<bool> {
        unsafe {
            let dict = (*value).data.dict;
            if !self.specials || (*dict).table.used != 2 {
                return None;
            }
            let ty = reovim_tv_dict_find(self.values, dict, c"_TYPE".as_ptr().cast(), 5);
            if ty.is_null() || (*ty).value.kind != LIST {
                return None;
            }
            let data = reovim_tv_dict_find(self.values, dict, c"_VAL".as_ptr().cast(), 4);
            if data.is_null() {
                return None;
            }
            let kind = (0..8).find(|&i| (*ty).value.data.list.cast_const() == *self.types.add(i));
            if !self.simple(0, value) {
                return Some(false);
            }
            let kind = kind?;
            let data = ptr::addr_of_mut!((*data).value);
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
                    if numbers[0] == 0 || numbers[1..].iter().any(|&n| n < 0) {
                        return None;
                    }
                    let unsigned = ((numbers[1] as u64) << 62)
                        | ((numbers[2] as u64) << 31)
                        | (numbers[3] as u64);
                    if numbers[0] > 0 {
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
                    if !reovim_encode_vim_list_to_buf(
                        self.evaluator,
                        list,
                        &mut length,
                        &mut buffer,
                    ) {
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
    unsafe fn one(&self, value: *mut Value) -> bool {
        unsafe {
            if !self.simple(0, value) {
                return false;
            }
            match (*value).kind {
                STRING => {
                    let text = (*value).data.string;
                    self.text(
                        6,
                        value,
                        text,
                        if text.is_null() {
                            0
                        } else {
                            garray::string_len(text)
                        },
                    )
                }
                NUMBER => self.numeric(3, value, (*value).data.number),
                FLOAT => {
                    let mut event = Event::new(5, value);
                    event.floating = (*value).data.float;
                    self.event(event)
                }
                BOOL => match (*value).data.small {
                    0 => self.numeric(2, value, 0),
                    1 => self.numeric(2, value, 1),
                    _ => true,
                },
                SPECIAL => {
                    if (*value).data.small == 0 {
                        self.simple(1, value)
                    } else {
                        true
                    }
                }
                BLOB => {
                    let blob = (*value).data.blob;
                    let mut event = Event::new(9, value);
                    event.container = blob.cast();
                    event.length = blob_len(blob) as usize;
                    self.event(event)
                }
                FUNC | PARTIAL => {
                    let partial = (*value).data.pointer.cast::<Partial>();
                    let name = if (*value).kind == FUNC {
                        (*value).data.string
                    } else if partial.is_null() {
                        ptr::null_mut()
                    } else {
                        reovim_partial_name(self.evaluator, partial)
                    };
                    let mut event = Event::new(10, value);
                    event.bytes = name;
                    if (*value).kind == PARTIAL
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
                    if (*value).kind == FUNC {
                        self.numeric(11, value, 0)
                            && self.numeric(12, value, -1)
                            && self.simple(13, value)
                    } else {
                        self.push(ConversionValue {
                            kind: 3,
                            value,
                            copy_id: self.copy_id.wrapping_sub(1),
                            data: ConversionPayload {
                                partial: ConversionPartial {
                                    stage: 0,
                                    partial: (*value).data.pointer.cast(),
                                },
                            },
                        });
                        true
                    }
                }
                LIST => {
                    let list = (*value).data.list;
                    if list_len(list) == 0 {
                        self.simple(14, value)
                    } else {
                        self.list(value, list, 1)
                    }
                }
                DICT => {
                    let location = ptr::addr_of_mut!((*value).data.dict);
                    if dict_len(*location) == 0 {
                        self.simple(18, value)
                    } else if let Some(ok) = self.special(value) {
                        ok
                    } else {
                        self.dict(value, location)
                    }
                }
                UNKNOWN => self.simple(25, value),
                _ => unreachable!(),
            }
        }
    }
    unsafe fn walk(&self, root: *mut Value) -> bool {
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
                        while (*slot).key.is_null() || (*slot).key == self.values.removed() {
                            slot = slot.add(1);
                        }
                        let item = dict_slot_item(slot);
                        (*frame).data.dict.todo -= 1;
                        (*frame).data.dict.slot = slot.add(1);
                        let key = dict_key(item);
                        if !self.text(7, ptr::null_mut(), key, garray::string_len(key))
                            || !self.simple(21, value)
                        {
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
                            if !self.simple(24, key) || !self.one(key) || !self.simple(21, value) {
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
                if !self.one(leaf) {
                    return false;
                }
            }
            true
        }
    }
}
pub(super) unsafe fn encode_walk(
    evaluator: *const EvaluatorHost,
    specials: bool,
    types: *const *const List,
    format: i32,
    output: *mut c_void,
    root: *mut Value,
    label: *const u8,
) -> i32 {
    unsafe {
        match format {
            0 => walk::<0>(evaluator, specials, types, output, root, label),
            1 => walk::<1>(evaluator, specials, types, output, root, label),
            2 => walk::<2>(evaluator, specials, types, output, root, label),
            3 => walk::<3>(evaluator, specials, types, output, root, label),
            _ => unreachable!(),
        }
    }
}
unsafe fn walk<const FORMAT: i32>(
    evaluator: *const EvaluatorHost,
    specials: bool,
    types: *const *const List,
    output: *mut c_void,
    root: *mut Value,
    label: *const u8,
) -> i32 {
    unsafe {
        let values = &crate::value::typval_retired::reovim_value_host;
        let _array = &*values.array();
        let mut storage = MaybeUninit::<Stack>::uninit();
        let stack = storage.as_mut_ptr();
        viml::initialize(stack);
        let walker = Walker::<FORMAT> {
            evaluator,
            specials,
            types,
            values,
            output,
            label,
            stack,
            copy_id: reovim_get_copyID(evaluator),
        };
        let result = walker.walk(root);
        viml::destroy(stack);
        i32::from(result)
    }
}

impl<const FORMAT: i32> Walker<'_, FORMAT> {
    fn frame(&self) -> EvaluatorFrame<'_> {
        unsafe {
            EvaluatorFrame {
                host: &*self.evaluator,
                expression: ExpressionFrame {
                    host: &*(*self.evaluator).expression(),
                    variables: [
                        std::cell::Cell::new(ptr::null_mut()),
                        std::cell::Cell::new(ptr::null_mut()),
                    ],
                },
            }
        }
    }
    unsafe fn write(&self, bytes: &[u8]) {
        unsafe {
            append(
                &self.frame(),
                self.output.cast(),
                bytes.as_ptr(),
                bytes.len(),
            )
        }
    }
    unsafe fn span(&self, bytes: *const u8, length: usize) {
        unsafe { append(&self.frame(), self.output.cast(), bytes, length) }
    }
    unsafe fn decimal(&self, mut number: u64, negative: bool) {
        unsafe {
            let mut buf = [0u8; 21];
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
            self.write(&buf[index..]);
        }
    }
    unsafe fn error(&self, message: &'static core::ffi::CStr) -> bool {
        unsafe {
            (crate::value::typval_retired::reovim_value_message)(
                crate::value::typval_retired::reovim_value_translate(message.as_ptr().cast()),
            );
            false
        }
    }
    unsafe fn quoted(&self, bytes: *const u8, length: usize) {
        unsafe {
            self.write(b"'");
            if !bytes.is_null() {
                let mut start = 0;
                for i in 0..length {
                    if *bytes.add(i) == b'\'' {
                        self.span(bytes.add(start), i - start + 1);
                        self.write(b"'");
                        start = i + 1;
                    }
                }
                self.span(bytes.add(start), length - start);
            }
            self.write(b"'");
        }
    }
    unsafe fn pack_check(&self) {
        unsafe {
            let p = self.output.cast::<PackerBuffer>();
            if (*p).end.offset_from((*p).position) < 18 {
                ((*p).flush)(p);
            }
        }
    }
    unsafe fn packed(&self, bytes: &[u8]) {
        unsafe {
            let p = self.output.cast::<PackerBuffer>();
            ptr::copy_nonoverlapping(bytes.as_ptr(), (*p).position, bytes.len());
            (*p).position = (*p).position.add(bytes.len());
        }
    }
    unsafe fn pack_raw(&self, bytes: *const u8, length: usize) {
        unsafe {
            let p = self.output.cast::<PackerBuffer>();
            if length > (*p).end.offset_from((*p).position) as usize {
                crate::event::packer::reserve_owned_raw(p.cast(), length);
            }
            let mut offset = 0;
            while offset < length {
                let remaining = (*p).end.offset_from((*p).position) as usize;
                let n = (length - offset).min(remaining);
                ptr::copy_nonoverlapping(bytes.add(offset), (*p).position, n);
                (*p).position = (*p).position.add(n);
                offset += n;
                if offset < length {
                    ((*p).flush)(p);
                }
            }
            self.pack_check();
        }
    }
    unsafe fn pack_uint(&self, number: u64) {
        let (buf, len) = encode_msgpack_uint(number);
        // SAFETY: `buf[..len]` is an initialized stack header slice.
        unsafe { self.packed(&buf[..len]) };
    }
    unsafe fn pack_integer(&self, number: i64) {
        let (buf, len) = encode_msgpack_int(number);
        // SAFETY: `buf[..len]` is an initialized stack header slice.
        unsafe { self.packed(&buf[..len]) };
    }
    unsafe fn pack_count(&self, count: usize, map: bool) {
        let (buf, len) = encode_msgpack_count(count, map);
        // SAFETY: `buf[..len]` is an initialized stack header slice.
        unsafe { self.packed(&buf[..len]) };
    }
    unsafe fn pack_string(&self, bytes: *const u8, length: usize, string: bool) {
        let (buf, len) = encode_msgpack_str_header(length, string);
        // SAFETY: `buf[..len]` is an initialized stack header slice and `bytes` has `length` bytes.
        unsafe {
            self.packed(&buf[..len]);
            self.pack_raw(bytes, length);
        }
    }
    unsafe fn output_event(&self, event: &Event) -> bool {
        unsafe {
            if FORMAT == 4 {
                return crate::upcalls_l6_api::reovim_upcall_l6a_output(self.output, event);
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
                    6 | 7 => self.pack_string(event.bytes, event.length, event.kind == 7),
                    8 => {
                        let len = event.length;
                        if len == 1 {
                            self.packed(&[0xd4]);
                        } else if len == 2 {
                            self.packed(&[0xd5]);
                        } else if len <= 0xff {
                            self.packed(&[0xc7]);
                        } else if len < 0xffff {
                            self.packed(&[0xc8]);
                            self.packed(&(len as u16).to_be_bytes());
                        } else if len < 0xffff_ffff {
                            self.packed(&[0xc9]);
                            self.packed(&(len as u32).to_be_bytes());
                        } else {
                            std::process::abort();
                        }
                        self.packed(&[event.number as u8]);
                        self.pack_raw(event.bytes, len);
                    }
                    9 => {
                        let blob = event.container.cast::<Blob>();
                        self.pack_string(
                            if blob.is_null() {
                                ptr::null()
                            } else {
                                (*blob).array.data
                            },
                            event.length,
                            false,
                        );
                    }
                    10 => {
                        return conv_error(
                            &frame,
                            crate::value::typval_retired::reovim_value_translate(
                                failed_function.as_ptr().cast(),
                            ),
                            self.stack.cast(),
                            self.label,
                        ) != 0;
                    }
                    14 | 15 => self.pack_count(event.length, false),
                    18 | 19 => self.pack_count(event.length, true),
                    23 => {
                        return conv_error(
                            &frame,
                            crate::value::typval_retired::reovim_value_translate(
                                c"E5005: Unable to dump %s: container references itself in %s"
                                    .as_ptr()
                                    .cast(),
                            ),
                            self.stack.cast(),
                            self.label,
                        ) != 0;
                    }
                    25 => {
                        crate::value::expression::evaluator::retired::hosts::internal_error(
                            c"_typval_encode_msgpack_convert_one_value()"
                                .as_ptr()
                                .cast(),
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
                        self.span(buf.as_ptr(), garray::string_len(buf.as_ptr()));
                    }
                }
                6 | 7 => {
                    if format == 2 {
                        if convert_to_json_string(
                            &frame,
                            self.output.cast(),
                            event.bytes,
                            event.length,
                        ) == 0
                        {
                            return false;
                        }
                    } else {
                        self.quoted(event.bytes, event.length);
                    }
                }
                8 => {
                    if format == 2 {
                        return self.error(c"E474: Unable to convert EXT string to JSON");
                    }
                }
                9 => {
                    let blob = event.container.cast::<Blob>();
                    let len = event.length;
                    let mut chunk = [0u8; 256];
                    let mut used = 0;
                    self.write(if format == 2 { b"[" } else { b"0z" });
                    for i in 0..len {
                        // At most comma/space + three decimal digits per byte.
                        if used > chunk.len() - 5 {
                            self.write(&chunk[..used]);
                            used = 0;
                        }
                        let byte = *(*blob).array.data.add(i);
                        if format == 2 {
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
                            let hex = b"0123456789ABCDEF";
                            chunk[used] = hex[(byte >> 4) as usize];
                            chunk[used + 1] = hex[(byte & 15) as usize];
                            used += 2;
                        }
                    }
                    self.write(&chunk[..used]);
                    if format == 2 {
                        self.write(b"]");
                    }
                }
                10 => {
                    if format == 2 {
                        return conv_error(
                            &frame,
                            crate::value::typval_retired::reovim_value_translate(
                                failed_function.as_ptr().cast(),
                            ),
                            self.stack.cast(),
                            self.label,
                        ) != 0;
                    }
                    if event.bytes.is_null() {
                        crate::value::expression::evaluator::retired::hosts::internal_error(
                            c"string(): NULL function name".as_ptr().cast(),
                        );
                        self.write(b"function(NULL");
                    } else {
                        self.write(b"function(");
                        let array = self.output.cast::<GArray>();
                        let offset = (*array).len as usize;
                        let prefix_len = garray::string_len(event.prefix);
                        self.span(event.prefix, prefix_len);
                        self.quoted(event.bytes, garray::string_len(event.bytes));
                        *(*array).data.add(offset) = b'\'';
                        ptr::copy(event.prefix, (*array).data.add(offset + 1), prefix_len);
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
                        let mut backref = 0;
                        while backref < (*self.stack).size {
                            let entry = &*(*self.stack).items.add(backref);
                            if entry.kind == event.container_kind
                                && (if entry.kind == 0 {
                                    entry.data.dict.dict.cast_const().cast()
                                } else {
                                    entry.data.list.list.cast_const().cast()
                                }) == event.container
                            {
                                break;
                            }
                            backref += 1;
                        }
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
                    crate::value::expression::evaluator::retired::hosts::internal_error(
                        match format {
                            0 => c"_typval_encode_string_convert_one_value()",
                            1 => c"_typval_encode_echo_convert_one_value()",
                            _ => c"_typval_encode_json_convert_one_value()",
                        }
                        .as_ptr()
                        .cast(),
                    );
                    return false;
                }
                _ => unreachable!(),
            }
            true
        }
    }
}

pub(super) unsafe fn encode(
    e: &EvaluatorFrame<'_>,
    output: *mut c_void,
    root: *mut Value,
    label: *const u8,
    format: i32,
) -> i32 {
    unsafe {
        encode_walk(
            e.host,
            format >= 2,
            (&raw const retired::eval_msgpack_type_lists).cast(),
            format,
            output,
            root,
            label,
        )
    }
}

/// API Object output uses ordinary dictionaries and consumes funcrefs atomically.
pub unsafe fn encode_api_objects(
    evaluator: *const EvaluatorHost,
    output: *mut c_void,
    root: *mut Value,
) -> i32 {
    unsafe {
        walk::<4>(
            evaluator,
            false,
            ptr::null(),
            output,
            root,
            c"vim_to_object argument".as_ptr().cast(),
        )
    }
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
}
