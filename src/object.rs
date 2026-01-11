use core::fmt;
// use std::hash::{DefaultHasher, Hash, Hasher};

pub(crate) enum Obj {
    String(ObjString),
}

impl Obj {
    pub(crate) fn is_string(&self) -> bool {
        matches!(self, Obj::String(_))
    }

    pub(crate) fn as_string(&self) -> &String {
        let Obj::String(s) = self else {
            panic!("Object is not a string.");
        };
        &s.chars
    }
}

impl fmt::Display for Obj {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Obj::String(s) => write!(f, "{}", s.chars),
        }
    }
}

//TODO
#[derive(Clone, PartialEq)]
pub(crate) struct ObjString {
    pub(crate) chars: String,
    pub(crate) hash: u32,
}

impl ObjString {
    pub(crate) fn new(chars: String) -> Self {
        let hash = Self::hash_string(&chars);

        Self { chars, hash }
    }

    fn hash_string(chars: &str) -> u32 {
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
