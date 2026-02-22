use std::{fmt, ptr::NonNull};

use crate::object::{Obj, ObjFunction, ObjString, ObjType, print_object};

#[derive(Clone)]
pub(crate) enum Value {
    Bool(bool),
    Nil,
    Number(f64),
    Obj(NonNull<Obj>),
}

impl Value {
    pub(crate) fn is_bool(&self) -> bool {
        matches!(self, Value::Bool(_))
    }

    pub(crate) fn is_nil(&self) -> bool {
        matches!(self, Value::Nil)
    }

    pub(crate) fn is_number(&self) -> bool {
        matches!(self, Value::Number(_))
    }

    pub(crate) fn is_string(&self) -> bool {
        match self {
            Value::Obj(obj) => unsafe { obj.as_ref().typ == ObjType::String },
            _ => false,
        }
    }

    fn as_obj(&self) -> NonNull<Obj> {
        let Value::Obj(obj) = self else {
            panic!("Value is not an object.");
        };
        *obj
    }

    pub(crate) fn as_bool(&self) -> bool {
        let Value::Bool(b) = self else {
            panic!("Value is not a boolean.");
        };
        *b
    }

    pub(crate) fn as_number(&self) -> f64 {
        let Value::Number(n) = self else {
            panic!("Value is not a number.");
        };
        *n
    }

    pub(crate) fn as_function(&self) -> &ObjFunction {
        let obj = self.as_obj();
        unsafe {
            if obj.as_ref().typ == ObjType::Function {
                obj.cast::<ObjFunction>().as_ref()
            } else {
                panic!("Object is not a function.");
            }
        }
    }

    pub(crate) fn as_function_non_null(&self) -> NonNull<ObjFunction> {
        let obj = self.as_obj();
        unsafe {
            if obj.as_ref().typ == ObjType::Function {
                obj.cast::<ObjFunction>()
            } else {
                panic!("Object is not a function.");
            }
        }
    }

    pub(crate) fn as_string_non_null(&self) -> NonNull<ObjString> {
        let obj = self.as_obj();
        unsafe {
            if obj.as_ref().typ == ObjType::String {
                obj.cast::<ObjString>()
            } else {
                panic!("Object is not a string.");
            }
        }
    }

    pub(crate) fn as_cstring(&self) -> &str {
        let obj = self.as_obj();
        unsafe {
            if obj.as_ref().typ == ObjType::String {
                &obj.cast::<ObjString>().as_ref().chars
            } else {
                panic!("Object is not a string.");
            }
        }
    }

    #[inline]
    pub(crate) fn from_obj<T>(obj: NonNull<T>) -> Value {
        Value::Obj(obj.cast::<Obj>())
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Value::Bool(b) => write!(f, "{}", b),
            Value::Nil => write!(f, "nil"),
            Value::Number(n) => write!(f, "{}", n),
            Value::Obj(obj) => print_object(f, *obj),
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Nil, Value::Nil) => true,
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::Obj(a), Value::Obj(b)) => a == b,
            _ => false,
        }
    }
}

pub(crate) struct ValueArray {
    pub(crate) values: Vec<Value>,
}

impl ValueArray {
    pub(crate) fn new() -> Self {
        Self { values: Vec::new() }
    }

    pub(crate) fn write(&mut self, value: Value) {
        self.values.push(value);
    }
}
