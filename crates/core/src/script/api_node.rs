//! API containers that are filled one element at a time.
use super::helpers;
pub(super) use crate::script::api_build::Slots;
use crate::{
    allocation::Arena,
    decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString},
};

/// An API value under construction.
pub(super) enum Node {
    Value(ApiObject),
    Array(Slots<ApiObject>),
    Dict(Slots<ApiPair>),
}

impl Node {
    pub(super) const NIL: Self = Self::Value(helpers::nil());

    /// An array or dict without slots: it holds no allocation that must be freed.
    pub(super) const EMPTY_ARRAY: Self = Self::Array(Slots::EMPTY);
    pub(super) const EMPTY_DICT: Self = Self::Dict(Slots::EMPTY);

    /// Adds `child` to this array.
    #[inline]
    pub(super) fn push_element(&mut self, child: ApiObject, expect_full: bool) {
        let Self::Array(elements) = self else {
            unreachable!("an array element outside an array");
        };
        elements.push(child);
        debug_assert!(!expect_full || elements.is_full());
    }

    /// Adds a pair named `key` to this dict; [`Self::set_value`] gives it its value.
    #[inline]
    pub(super) fn push_key(&mut self, key: ApiString) {
        let Self::Dict(pairs) = self else {
            unreachable!("a key outside a dict");
        };
        pairs.push(ApiPair {
            key,
            value: helpers::nil(),
        });
    }

    /// Sets the value of the pair that the last [`Self::push_key`] added.
    #[inline]
    pub(super) fn set_value(&mut self, child: ApiObject, expect_full: bool) {
        let Self::Dict(pairs) = self else {
            unreachable!("a pair outside a dict");
        };
        pairs.last_mut().expect("a value follows its key").value = child;
        debug_assert!(!expect_full || pairs.is_full());
    }

    #[inline]
    pub(super) fn finish(self) -> ApiObject {
        match self {
            Self::Value(object) => object,
            Self::Array(elements) => helpers::array(elements.into_array()),
            Self::Dict(pairs) => helpers::dictionary(pairs.into_dict()),
        }
    }
}

const INLINE_DEPTH: usize = 16;

/// The values under construction, innermost last. Nesting up to `INLINE_DEPTH` needs no heap.
pub(super) struct NodeStack {
    inline: [Node; INLINE_DEPTH],
    inline_len: usize,
    deep: Vec<Node>,
}

impl NodeStack {
    pub(super) const fn new() -> Self {
        Self {
            inline: [const { Node::NIL }; INLINE_DEPTH],
            inline_len: 0,
            deep: Vec::new(),
        }
    }

    pub(super) const fn len(&self) -> usize {
        self.inline_len + self.deep.len()
    }

    #[inline]
    pub(super) fn push(&mut self, node: Node) {
        match self.inline.get_mut(self.inline_len) {
            Some(slot) => {
                *slot = node;
                self.inline_len += 1;
            }
            None => self.deep.push(node),
        }
    }

    #[inline]
    pub(super) fn pop(&mut self) -> Node {
        self.deep.pop().unwrap_or_else(|| {
            self.inline_len -= 1;
            core::mem::replace(&mut self.inline[self.inline_len], Node::NIL)
        })
    }

    #[inline]
    pub(super) fn last_mut(&mut self) -> &mut Node {
        match self.deep.last_mut() {
            Some(node) => node,
            None => &mut self.inline[self.inline_len - 1],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::helpers::{array_items, dict_pairs, string_bytes},
        event_args::ApiValue,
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
        let mut stack = NodeStack::new();
        let depth = INLINE_DEPTH as i64 + 5;
        for n in 0..depth {
            stack.push(number(n));
            assert_eq!(stack.len() as i64, n + 1);
        }
        *stack.last_mut() = number(100);
        assert_eq!(integer(&stack.pop().finish()), Some(100));
        for n in (0..depth - 1).rev() {
            assert_eq!(integer(&stack.pop().finish()), Some(n));
        }
        assert_eq!(stack.len(), 0);
    }

    #[test]
    fn containers_are_filled_in_order() {
        helpers::with_scratch_arena(|arena| {
            let mut array = Node::Array(Slots::objects(Some(arena), 2));
            array.push_element(number(7).finish(), false);
            array.push_element(number(8).finish(), true);
            let mut dict = Node::Dict(Slots::pairs(Some(arena), 1));
            dict.push_key(helpers::arena_bytes(Some(arena), b"list"));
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
