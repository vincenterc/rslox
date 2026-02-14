use std::rc::Rc;
use std::{cell::RefCell, fmt};

use crate::{chunk::Chunk, value::Value};
// use std::hash::{DefaultHasher, Hash, Hasher};

pub(crate) enum Obj {
    Closure(Rc<ObjClosure>),
    Function(Rc<ObjFunction>),
    Native(ObjNative),
    String(Rc<ObjString>),
    Upvalue(ObjUpvalue),
}

impl Obj {
    pub(crate) fn is_string(&self) -> bool {
        matches!(self, Obj::String(_))
    }

    pub(crate) fn as_function(&self) -> Rc<ObjFunction> {
        let Obj::Function(f) = self else {
            panic!("Object is not a function.");
        };
        f.clone()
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
            _ => false,
        }
    }
}

impl fmt::Display for Obj {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Obj::Closure(c) => print_function(f, &c.function),
            Obj::Function(fun) => print_function(f, fun),
            Obj::Native(_) => write!(f, "<native fn>"),
            Obj::String(s) => write!(f, "{}", s.chars),
            Obj::Upvalue(_) => write!(f, "upvalue"),
        }
    }
}

fn print_function(f: &mut fmt::Formatter, function: &Rc<ObjFunction>) -> fmt::Result {
    if let Some(s) = &function.name {
        write!(f, "<fn {}>", s.chars)
    } else {
        write!(f, "<script>")
    }
}

pub(crate) struct ObjFunction {
    pub(crate) arity: usize,
    pub(crate) upvalue_count: usize,
    pub(crate) chunk: Chunk,
    pub(crate) name: Option<Rc<ObjString>>,
}

impl ObjFunction {
    pub(crate) fn new(name: Option<Rc<ObjString>>) -> Self {
        Self {
            arity: 0,
            upvalue_count: 0,
            name,
            chunk: Chunk::new(),
        }
    }
}

pub(crate) type NativeFn = fn(usize, &[Value]) -> Value;

pub(crate) struct ObjNative {
    pub(crate) function: NativeFn,
}

impl ObjNative {
    pub(crate) fn new(function: NativeFn) -> Self {
        Self { function }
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

pub(crate) enum UpvalueState {
    Open(usize),
    Closed(Value),
}

pub(crate) struct ObjUpvalue {
    pub(crate) state: UpvalueState,
}

impl ObjUpvalue {
    pub(crate) fn new(slot: usize) -> Self {
        Self {
            state: UpvalueState::Open(slot),
        }
    }
}

pub(crate) struct ObjClosure {
    pub(crate) function: Rc<ObjFunction>,
    pub(crate) upvalues: Vec<Rc<RefCell<ObjUpvalue>>>,
}

impl ObjClosure {
    pub(crate) fn new(function: Rc<ObjFunction>) -> Self {
        Self {
            function,
            upvalues: Vec::new(),
        }
    }
}
