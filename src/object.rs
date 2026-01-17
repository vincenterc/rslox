use core::fmt;
use std::rc::Rc;
// use std::hash::{DefaultHasher, Hash, Hasher};

pub(crate) enum Obj {
    String(Rc<ObjString>),
}

impl Obj {
    pub(crate) fn is_string(&self) -> bool {
        matches!(self, Obj::String(_))
    }

    pub(crate) fn as_string(&self) -> Rc<ObjString> {
        let Obj::String(s) = self else {
            panic!("Object is not a string.");
        };
        s.clone()
    }

    pub(crate) fn as_cstring(&self) -> &String {
        let Obj::String(s) = self else {
            panic!("Object is not a string.");
        };
        &s.chars
    }
}

impl PartialEq for Obj {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Obj::String(a), Obj::String(b)) => Rc::ptr_eq(a, b),
        }
    }
}

impl fmt::Display for Obj {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Obj::String(s) => write!(f, "{}", s.chars),
        }
    }
}

pub(crate) struct ObjString {
    pub(crate) chars: String,
    pub(crate) hash: u32,
}

impl ObjString {
    pub(crate) fn new(chars: String, hash: u32) -> Self {
        Self { chars, hash }
    }

    pub(crate) fn hash_string(chars: &str) -> u32 {
        let hash: u32 = 2166136261; // FNV offset basis
        let prime: u32 = 16777619; // FNV prime

        chars
            .as_bytes()
            .iter()
            .fold(hash, |acc, &byte| (acc ^ (byte as u32)).wrapping_mul(prime))

        // Use Hasher trait:
        // let mut hasher = DefaultHasher::new();
        // chars.hash(&mut hasher);
        // hasher.finish() as u32
    }
}
