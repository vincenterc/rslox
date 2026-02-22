use std::fmt;
use std::ptr::NonNull;

use crate::{chunk::Chunk, value::Value};
// use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(PartialEq)]
pub(crate) enum ObjType {
    Closure,
    Function,
    Native,
    String,
    Upvalue,
}

#[repr(C)]
pub(crate) struct Obj {
    pub(crate) typ: ObjType,
}

pub(crate) fn print_object(f: &mut fmt::Formatter, obj: NonNull<Obj>) -> fmt::Result {
    unsafe {
        match obj.as_ref().typ {
            ObjType::Closure => {
                print_function(f, obj.cast::<ObjClosure>().as_ref().function.as_ref())
            }
            ObjType::Function => print_function(f, obj.cast::<ObjFunction>().as_ref()),
            ObjType::Native => write!(f, "<native fn>"),
            ObjType::String => {
                write!(f, "{}", &obj.cast::<ObjString>().as_ref().chars)
            }
            ObjType::Upvalue => write!(f, "upvalue"),
        }
    }
}

fn print_function(f: &mut fmt::Formatter, function: &ObjFunction) -> fmt::Result {
    if let Some(s) = &function.name {
        write!(f, "<fn {}>", unsafe { &s.as_ref().chars })
    } else {
        write!(f, "<script>")
    }
}

#[repr(C)]
pub(crate) struct ObjFunction {
    header: Obj,
    pub(crate) arity: usize,
    pub(crate) upvalue_count: usize,
    pub(crate) chunk: Chunk,
    pub(crate) name: Option<NonNull<ObjString>>,
}

impl ObjFunction {
    pub(crate) fn new(name: Option<NonNull<ObjString>>) -> Self {
        Self {
            header: Obj {
                typ: ObjType::Function,
            },
            arity: 0,
            upvalue_count: 0,
            name,
            chunk: Chunk::new(),
        }
    }

    pub(crate) fn name(&self) -> Option<&ObjString> {
        unsafe { self.name.map(|n| n.as_ref()) }
    }
}

pub(crate) type NativeFn = fn(usize, &[Value]) -> Value;

#[repr(C)]
pub(crate) struct ObjNative {
    header: Obj,
    pub(crate) function: NativeFn,
}

impl ObjNative {
    pub(crate) fn new(function: NativeFn) -> Self {
        Self {
            header: Obj {
                typ: ObjType::Native,
            },
            function,
        }
    }
}

#[repr(C)]
pub(crate) struct ObjString {
    header: Obj,
    pub(crate) chars: String,
    pub(crate) hash: u32,
}

impl ObjString {
    pub(crate) fn new(chars: String, hash: u32) -> Self {
        Self {
            header: Obj {
                typ: ObjType::String,
            },
            chars,
            hash,
        }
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

#[repr(C)]
pub(crate) struct ObjUpvalue {
    header: Obj,
    pub(crate) state: UpvalueState,
}

impl ObjUpvalue {
    pub(crate) fn new(slot: usize) -> Self {
        Self {
            header: Obj {
                typ: ObjType::Upvalue,
            },
            state: UpvalueState::Open(slot),
        }
    }
}

#[repr(C)]
pub(crate) struct ObjClosure {
    header: Obj,
    pub(crate) function: NonNull<ObjFunction>,
    pub(crate) upvalues: Vec<NonNull<ObjUpvalue>>,
}

impl ObjClosure {
    pub(crate) fn new(function: NonNull<ObjFunction>) -> Self {
        Self {
            header: Obj {
                typ: ObjType::Closure,
            },
            function,
            upvalues: Vec::new(),
        }
    }

    pub(crate) fn function(&self) -> &ObjFunction {
        unsafe { self.function.as_ref() }
    }
}

pub(crate) fn allocate_obj<T>(obj: T) -> NonNull<T> {
    let boxed = Box::new(obj);
    unsafe { NonNull::new_unchecked(Box::into_raw(boxed)) }
}
