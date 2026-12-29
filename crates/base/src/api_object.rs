//! The values of nvim's API as C lays them out (`Object`, `Array`, `Dict`). They are plain data: who made
//! one knows what owns its memory, an [`Arena`](crate::allocation::Arena) or the editor heap.
use crate::api_string::ApiString;
use core::ptr;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiArray {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut ApiObject,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiDict {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut ApiPair,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiPair {
    pub key: ApiString,
    pub value: ApiObject,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union ApiData {
    pub floating: f64,
    pub lua_ref: i32,
    pub boolean: bool,
    pub integer: i64,
    pub array: ApiArray,
    pub string: ApiString,
    pub dict: ApiDict,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiObject {
    pub kind: i32,
    pub data: ApiData,
}

impl ApiArray {
    pub const EMPTY: Self = Self {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    };
}
impl ApiDict {
    pub const EMPTY: Self = Self {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    };
}
impl ApiObject {
    /// The nil value, with all of its words zero.
    pub const NIL: Self = Self {
        kind: 0,
        data: ApiData {
            array: ApiArray::EMPTY,
        },
    };
}
impl ApiPair {
    /// Nil for a null key.
    pub const BLANK: Self = Self {
        key: ApiString {
            data: ptr::null_mut(),
            size: 0,
        },
        value: ApiObject::NIL,
    };
}

impl Default for ApiArray {
    fn default() -> Self {
        Self::EMPTY
    }
}
impl Default for ApiDict {
    fn default() -> Self {
        Self::EMPTY
    }
}
/// The nil value.
impl Default for ApiObject {
    #[inline]
    fn default() -> Self {
        Self::NIL
    }
}
impl Default for ApiPair {
    #[inline]
    fn default() -> Self {
        Self::BLANK
    }
}
impl From<ApiString> for ApiObject {
    fn from(string: ApiString) -> Self {
        Self {
            kind: 4,
            data: ApiData { string },
        }
    }
}
impl From<ApiArray> for ApiObject {
    fn from(array: ApiArray) -> Self {
        Self {
            kind: 5,
            data: ApiData { array },
        }
    }
}
impl From<ApiDict> for ApiObject {
    fn from(dict: ApiDict) -> Self {
        Self {
            kind: 6,
            data: ApiData { dict },
        }
    }
}
