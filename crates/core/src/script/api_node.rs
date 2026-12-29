//! API containers that are filled one element at a time.
pub use super::api_build::Slots;
use super::{
    api_build::{array, nil},
    api_object::{ApiObject, ApiPair, ApiString, dictionary},
};

/// An API value under construction.
pub enum Node {
    Value(ApiObject),
    Array(Slots<ApiObject>),
    Dict(Slots<ApiPair>),
}

impl Node {
    pub const NIL: Self = Self::Value(nil());

    /// An array or dict without slots: it holds no allocation that must be freed.
    pub const EMPTY_ARRAY: Self = Self::Array(Slots::EMPTY);
    pub const EMPTY_DICT: Self = Self::Dict(Slots::EMPTY);

    /// Adds `child` to this array.
    #[inline]
    pub fn push_element(&mut self, child: ApiObject, expect_full: bool) {
        let Self::Array(elements) = self else {
            unreachable!("an array element outside an array");
        };
        elements.push(child);
        debug_assert!(!expect_full || elements.is_full());
    }

    /// Adds a pair named `key` to this dict; [`Self::set_value`] gives it its value.
    #[inline]
    pub fn push_key(&mut self, key: ApiString) {
        let Self::Dict(pairs) = self else {
            unreachable!("a key outside a dict");
        };
        pairs.push(ApiPair { key, value: nil() });
    }

    /// Sets the value of the pair that the last [`Self::push_key`] added.
    #[inline]
    pub fn set_value(&mut self, child: ApiObject, expect_full: bool) {
        let Self::Dict(pairs) = self else {
            unreachable!("a pair outside a dict");
        };
        pairs.last_mut().expect("a value follows its key").value = child;
        debug_assert!(!expect_full || pairs.is_full());
    }

    /// Adds `child` to this array, or as the value of the last key of this dict.
    #[inline]
    pub fn add(&mut self, child: ApiObject) {
        match self {
            Self::Array(_) => self.push_element(child, false),
            _ => self.set_value(child, false),
        }
    }

    #[inline]
    pub fn finish(self) -> ApiObject {
        match self {
            Self::Value(object) => object,
            Self::Array(elements) => array(elements.into_array()),
            Self::Dict(pairs) => dictionary(pairs.into_dict()),
        }
    }
}

const INLINE_DEPTH: usize = 16;

/// The values under construction, innermost last. Nesting up to `INLINE_DEPTH` needs no heap.
pub struct NodeStack {
    inline: [Node; INLINE_DEPTH],
    inline_len: usize,
    deep: Vec<Node>,
}

impl Default for NodeStack {
    #[inline]
    fn default() -> Self {
        Self {
            inline: [const { Node::NIL }; INLINE_DEPTH],
            inline_len: 0,
            deep: Vec::new(),
        }
    }
}

impl NodeStack {
    pub const fn depth(&self) -> usize {
        self.inline_len + self.deep.len()
    }

    #[inline]
    pub fn push(&mut self, node: Node) {
        match self.inline.get_mut(self.inline_len) {
            Some(slot) => {
                *slot = node;
                self.inline_len += 1;
            }
            None => self.deep.push(node),
        }
    }

    #[inline]
    pub fn pop(&mut self) -> Node {
        self.deep.pop().unwrap_or_else(|| {
            self.inline_len -= 1;
            core::mem::replace(&mut self.inline[self.inline_len], Node::NIL)
        })
    }

    /// What a walk that ended in the middle has made: the outermost container with the elements that were
    /// complete, or nil. nvim gives up the memory of what was begun inside of it as well.
    pub fn unfinished(mut self) -> ApiObject {
        while self.depth() > 1 {
            self.pop();
        }
        if self.depth() == 0 {
            return nil();
        }
        let mut outermost = self.pop();
        if let Node::Dict(pairs) = &mut outermost {
            // A key without its value.
            pairs.give_up_last();
        }
        outermost.finish()
    }

    #[inline]
    pub fn last_mut(&mut self) -> &mut Node {
        match self.deep.last_mut() {
            Some(node) => node,
            None => &mut self.inline[self.inline_len - 1],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::{
        api_build::{arena_bytes, with_scratch_arena},
        api_object::{ApiArray, ApiData, ApiDict},
        api_value::{ApiValue, array_items, dict_pairs, string_bytes},
    };

    fn number(integer: i64) -> Node {
        Node::Value(ApiObject {
            kind: 2,
            data: ApiData { integer },
        })
    }

    fn integer(object: &ApiObject) -> Option<i64> {
        match ApiValue::decode(object)? {
            ApiValue::Integer(n) => Some(n),
            _ => None,
        }
    }

    #[test]
    fn the_stack_keeps_its_order_past_the_inline_depth() {
        let mut stack = NodeStack::default();
        let depth = INLINE_DEPTH as i64 + 5;
        for n in 0..depth {
            stack.push(number(n));
            assert_eq!(stack.depth() as i64, n + 1);
        }
        *stack.last_mut() = number(100);
        assert_eq!(integer(&stack.pop().finish()), Some(100));
        for n in (0..depth - 1).rev() {
            assert_eq!(integer(&stack.pop().finish()), Some(n));
        }
        assert_eq!(stack.depth(), 0);
    }

    #[test]
    fn containers_are_filled_in_order() {
        with_scratch_arena(|arena| {
            let mut array = Node::Array(Slots::objects(Some(arena), 2));
            array.push_element(number(7).finish(), false);
            array.push_element(number(8).finish(), true);
            let mut dict = Node::Dict(Slots::pairs(Some(arena), 1));
            dict.push_key(arena_bytes(Some(arena), b"list"));
            dict.set_value(array.finish(), true);

            let object = dict.finish();
            let Some(ApiValue::Dict(dict)) = ApiValue::decode(&object) else {
                panic!("not a dict");
            };
            let [pair] = dict_pairs(dict) else {
                panic!("not one pair");
            };
            assert_eq!(string_bytes(&pair.key), b"list");
            let Some(ApiValue::Array(array)) = ApiValue::decode(&pair.value) else {
                panic!("not an array");
            };
            let numbers: Vec<_> = array_items(array).iter().filter_map(integer).collect();
            assert_eq!(numbers, [7, 8]);
        });
    }

    #[test]
    fn an_unfinished_walk_leaves_what_was_complete() {
        assert!(matches!(
            ApiValue::decode(&NodeStack::default().unfinished()),
            Some(ApiValue::Nil)
        ));
        with_scratch_arena(|arena| {
            let mut stack = NodeStack::default();
            stack.push(Node::Dict(Slots::pairs(Some(arena), 2)));
            stack.last_mut().push_key(arena_bytes(Some(arena), b"a"));
            stack.last_mut().set_value(number(1).finish(), false);
            stack.last_mut().push_key(arena_bytes(Some(arena), b"b"));
            stack.push(Node::Array(Slots::objects(Some(arena), 1)));
            let object = stack.unfinished();
            let Some(ApiValue::Dict(dict)) = ApiValue::decode(&object) else {
                panic!("not a dict");
            };
            let [pair] = dict_pairs(dict) else {
                panic!("not one pair");
            };
            assert_eq!(string_bytes(&pair.key), b"a");
            assert_eq!(integer(&pair.value), Some(1));
        });
    }

    #[test]
    fn a_container_without_slots_is_empty() {
        for (node, kind) in [(Node::EMPTY_ARRAY, 5), (Node::EMPTY_DICT, 6)] {
            let object = node.finish();
            assert_eq!(object.kind, kind);
            assert!(matches!(
                ApiValue::decode(&object),
                Some(
                    ApiValue::Array(ApiArray { size: 0, .. })
                        | ApiValue::Dict(ApiDict { size: 0, .. })
                )
            ));
        }
    }
}
