use std::{fmt, rc::Rc};

use crate::object::{NativeFn, Obj, ObjFunction, ObjString};

#[derive(Clone)]
pub(crate) enum Value {
    Bool(bool),
    Nil,
    Number(f64),
    Obj(Rc<Obj>),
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

    fn is_function(&self) -> bool {
        match self {
            Value::Obj(obj) => obj.is_function(),
            _ => false,
        }
    }

    fn is_native(&self) -> bool {
        match self {
            Value::Obj(obj) => obj.is_native(),
            _ => false,
        }
    }

    pub(crate) fn is_string(&self) -> bool {
        match self {
            Value::Obj(obj) => obj.is_string(),
            _ => false,
        }
    }

    fn as_obj(&self) -> &Rc<Obj> {
        let Value::Obj(obj) = self else {
            panic!("Value is not an object.");
        };
        obj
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

    fn as_function(&self) -> Rc<ObjFunction> {
        self.as_obj().as_function()
    }

    fn as_native(&self) -> NativeFn {
        self.as_obj().as_native()
    }

    pub(crate) fn as_string(&self) -> Rc<ObjString> {
        self.as_obj().as_string()
    }

    pub(crate) fn as_cstring(&self) -> &String {
        self.as_obj().as_cstring()
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Bool(b) => write!(f, "{}", b),
            Value::Nil => write!(f, "nil"),
            Value::Number(n) => write!(f, "{}", n),
            Value::Obj(obj) => write!(f, "{}", obj),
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
