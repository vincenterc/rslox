use std::{borrow::Cow, num::NonZeroUsize};

use crate::{chunk::Chunk, table::Table, value::Value};
// use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ObjIdx(pub(crate) NonZeroUsize);

impl ObjIdx {
    #[inline]
    pub(crate) fn is_class(self, objects: &[Option<ObjSlot>]) -> bool {
        self.as_obj_slot(objects).obj.is_class()
    }

    #[inline]
    pub(crate) fn is_instance(self, objects: &[Option<ObjSlot>]) -> bool {
        self.as_obj_slot(objects).obj.is_instance()
    }

    #[inline]
    pub(crate) fn is_string(self, objects: &[Option<ObjSlot>]) -> bool {
        self.as_obj_slot(objects).obj.is_string()
    }

    #[inline]
    pub(crate) fn as_obj_slot(self, objects: &[Option<ObjSlot>]) -> &ObjSlot {
        objects[usize::from(self)]
            .as_ref()
            .expect("ObjIdx is invalid.")
    }

    #[inline]
    pub(crate) fn as_obj_slot_mut(self, objects: &mut [Option<ObjSlot>]) -> &mut ObjSlot {
        objects[usize::from(self)]
            .as_mut()
            .expect("ObjIdx is invalid.")
    }

    #[inline]
    pub(crate) fn as_class(self, objects: &[Option<ObjSlot>]) -> &ObjClass {
        self.as_obj_slot(objects).obj.as_class()
    }

    #[inline]
    pub(crate) fn as_class_mut(self, objects: &mut [Option<ObjSlot>]) -> &mut ObjClass {
        self.as_obj_slot_mut(objects).obj.as_class_mut()
    }

    #[inline]
    pub(crate) fn as_closure(self, objects: &[Option<ObjSlot>]) -> &ObjClosure {
        self.as_obj_slot(objects).obj.as_closure()
    }

    #[inline]
    pub(crate) fn as_function(self, objects: &[Option<ObjSlot>]) -> &ObjFunction {
        self.as_obj_slot(objects).obj.as_function()
    }

    #[inline]
    pub(crate) fn as_function_mut(self, objects: &mut [Option<ObjSlot>]) -> &mut ObjFunction {
        self.as_obj_slot_mut(objects).obj.as_function_mut()
    }

    #[inline]
    pub(crate) fn as_instance(self, objects: &[Option<ObjSlot>]) -> &ObjInstance {
        self.as_obj_slot(objects).obj.as_instance()
    }

    #[inline]
    pub(crate) fn as_instance_mut(self, objects: &mut [Option<ObjSlot>]) -> &mut ObjInstance {
        self.as_obj_slot_mut(objects).obj.as_instance_mut()
    }

    #[inline]
    pub(crate) fn as_string(self, objects: &[Option<ObjSlot>]) -> &ObjString {
        self.as_obj_slot(objects).obj.as_string()
    }

    #[inline]
    pub(crate) fn as_cstring(self, objects: &[Option<ObjSlot>]) -> &str {
        &self.as_string(objects).chars
    }

    #[inline]
    pub(crate) fn as_upvalue(self, objects: &[Option<ObjSlot>]) -> &ObjUpvalue {
        self.as_obj_slot(objects).obj.as_upvalue()
    }

    #[inline]
    pub(crate) fn as_upvalue_mut(self, objects: &mut [Option<ObjSlot>]) -> &mut ObjUpvalue {
        self.as_obj_slot_mut(objects).obj.as_upvalue_mut()
    }

    pub(crate) fn display_with(self, objects: &[Option<ObjSlot>]) -> Cow<'_, str> {
        self.as_obj_slot(objects).obj.display_with(objects)
    }
}

impl From<usize> for ObjIdx {
    fn from(value: usize) -> Self {
        Self(NonZeroUsize::new(value).expect("Non zero integer is expected."))
    }
}

impl From<ObjIdx> for usize {
    fn from(value: ObjIdx) -> Self {
        value.0.get()
    }
}

pub(crate) struct ObjSlot {
    pub(crate) is_marked: bool,
    pub(crate) obj: Obj,
}

impl ObjSlot {
    pub(crate) fn new(obj: Obj) -> Self {
        Self {
            is_marked: false,
            obj,
        }
    }
}

pub(crate) enum Obj {
    BoundMethod(ObjBoundMethod),
    Class(ObjClass),
    Closure(ObjClosure),
    Function(ObjFunction),
    Instance(ObjInstance),
    Native(ObjNative),
    String(ObjString),
    Upvalue(ObjUpvalue),
}

impl Obj {
    #[inline]
    fn is_class(&self) -> bool {
        matches!(self, Obj::Class(_))
    }

    #[inline]
    fn is_instance(&self) -> bool {
        matches!(self, Obj::Instance(_))
    }

    #[inline]
    fn is_string(&self) -> bool {
        matches!(self, Obj::String(_))
    }

    #[inline]
    fn as_class(&self) -> &ObjClass {
        let Obj::Class(c) = self else {
            panic!("Object is not a class.");
        };
        c
    }

    #[inline]
    fn as_class_mut(&mut self) -> &mut ObjClass {
        let Obj::Class(c) = self else {
            panic!("Object is not a class.");
        };
        c
    }

    #[inline]
    fn as_closure(&self) -> &ObjClosure {
        let Obj::Closure(c) = self else {
            panic!("Object is not a closure.");
        };
        c
    }

    #[inline]
    fn as_function(&self) -> &ObjFunction {
        let Obj::Function(f) = self else {
            panic!("Object is not a function.");
        };
        f
    }

    #[inline]
    fn as_function_mut(&mut self) -> &mut ObjFunction {
        let Obj::Function(f) = self else {
            panic!("Object is not a function.");
        };
        f
    }

    #[inline]
    fn as_instance(&self) -> &ObjInstance {
        let Obj::Instance(i) = self else {
            panic!("Object is not an instance.");
        };
        i
    }

    #[inline]
    fn as_instance_mut(&mut self) -> &mut ObjInstance {
        let Obj::Instance(i) = self else {
            panic!("Object is not an instance.");
        };
        i
    }

    #[inline]
    fn as_string(&self) -> &ObjString {
        let Obj::String(s) = self else {
            panic!("Object is not a string.");
        };
        s
    }

    #[inline]
    fn as_upvalue(&self) -> &ObjUpvalue {
        let Obj::Upvalue(u) = self else {
            panic!("Object is not an upvalue.");
        };
        u
    }

    #[inline]
    fn as_upvalue_mut(&mut self) -> &mut ObjUpvalue {
        let Obj::Upvalue(u) = self else {
            panic!("Object is not an upvalue.");
        };
        u
    }

    fn display_with<'a>(&self, objects: &'a [Option<ObjSlot>]) -> Cow<'a, str> {
        match self {
            Obj::BoundMethod(b) => print_function(
                b.method.as_closure(objects).function.as_function(objects),
                objects,
            ),
            Obj::Class(c) => Cow::Borrowed(c.name.as_cstring(objects)),
            Obj::Closure(c) => print_function(c.function.as_function(objects), objects),
            Obj::Function(fun) => print_function(fun, objects),
            Obj::Instance(i) => Cow::Owned(format!("{} instance", i.class.display_with(objects))),
            Obj::Native(_) => Cow::Borrowed("<native fn>"),
            Obj::String(s) => Cow::Owned(s.chars.clone()),
            Obj::Upvalue(_) => Cow::Borrowed("upvalue"),
        }
    }

    #[cfg(feature = "debug_log_gc")]
    pub(crate) fn type_name(&self) -> u8 {
        match self {
            Obj::BoundMethod(_) => 0,
            Obj::Class(_) => 1,
            Obj::Closure(_) => 2,
            Obj::Function(_) => 3,
            Obj::Instance(_) => 4,
            Obj::Native(_) => 5,
            Obj::String(_) => 6,
            Obj::Upvalue(_) => 7,
        }
    }
}

fn print_function(function: &ObjFunction, objects: &[Option<ObjSlot>]) -> Cow<'static, str> {
    if let Some(s) = function.name {
        Cow::Owned(format!("<fn {}>", s.as_cstring(objects)))
    } else {
        Cow::Borrowed("<script>")
    }
}

pub(crate) struct ObjFunction {
    pub(crate) arity: usize,
    pub(crate) upvalue_count: usize,
    pub(crate) chunk: Chunk,
    pub(crate) name: Option<ObjIdx>,
}

impl ObjFunction {
    pub(crate) fn new(name: Option<ObjIdx>) -> Self {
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
    pub(crate) function: ObjIdx,
    pub(crate) upvalues: Vec<ObjIdx>,
}

impl ObjClosure {
    pub(crate) fn new(function: ObjIdx) -> Self {
        Self {
            function,
            upvalues: Vec::new(),
        }
    }
}

pub(crate) struct ObjClass {
    pub(crate) name: ObjIdx,
    pub(crate) methods: Table,
}

impl ObjClass {
    pub(crate) fn new(name: ObjIdx) -> Self {
        Self {
            name,
            methods: Table::new(),
        }
    }
}

pub(crate) struct ObjInstance {
    pub(crate) class: ObjIdx,
    pub(crate) fields: Table,
}

impl ObjInstance {
    pub(crate) fn new(class: ObjIdx) -> Self {
        Self {
            class,
            fields: Table::new(),
        }
    }
}

pub(crate) struct ObjBoundMethod {
    pub(crate) receiver: Value,
    pub(crate) method: ObjIdx, // ObjClosure
}

impl ObjBoundMethod {
    pub(crate) fn new(receiver: Value, method: ObjIdx) -> Self {
        Self { receiver, method }
    }
}
