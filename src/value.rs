use std::borrow::Cow;

use crate::object::{ObjClass, ObjIdx, ObjInstance, ObjSlot};

#[derive(Clone, Copy)]
pub(crate) enum Value {
    Bool(bool),
    Nil,
    Number(f64),
    Obj(ObjIdx),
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

    #[inline]
    pub(crate) fn is_class(&self, objects: &[Option<ObjSlot>]) -> bool {
        match self {
            Value::Obj(obj_idx) => obj_idx.is_class(objects),
            _ => false,
        }
    }

    pub(crate) fn is_instance(&self, objects: &[Option<ObjSlot>]) -> bool {
        match self {
            Value::Obj(obj_idx) => obj_idx.is_instance(objects),
            _ => false,
        }
    }

    pub(crate) fn is_string(&self, objects: &[Option<ObjSlot>]) -> bool {
        match self {
            Value::Obj(obj_idx) => obj_idx.is_string(objects),
            _ => false,
        }
    }

    pub(crate) fn as_obj_idx(&self) -> ObjIdx {
        let Value::Obj(obj_idx) = self else {
            panic!("Value is not an object.");
        };
        *obj_idx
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

    #[inline]
    pub(crate) fn as_class<'a>(&self, objects: &'a [Option<ObjSlot>]) -> &'a ObjClass {
        let Value::Obj(obj_idx) = self else {
            panic!("Value is not a class.");
        };
        obj_idx.as_class(objects)
    }

    pub(crate) fn as_class_mut<'a>(&self, objects: &'a mut [Option<ObjSlot>]) -> &'a mut ObjClass {
        let Value::Obj(obj_idx) = self else {
            panic!("Value is not a class.");
        };
        obj_idx.as_class_mut(objects)
    }

    pub(crate) fn as_instance<'a>(&self, objects: &'a [Option<ObjSlot>]) -> &'a ObjInstance {
        let Value::Obj(obj_idx) = self else {
            panic!("Value is not an object.");
        };
        obj_idx.as_instance(objects)
    }

    pub(crate) fn as_instance_mut<'a>(
        &self,
        objects: &'a mut [Option<ObjSlot>],
    ) -> &'a mut ObjInstance {
        let Value::Obj(obj_idx) = self else {
            panic!("Value is not an object.");
        };
        obj_idx.as_instance_mut(objects)
    }

    pub(crate) fn display_with<'a>(&self, objects: &'a [Option<ObjSlot>]) -> Cow<'a, str> {
        match self {
            Value::Bool(b) => Cow::Borrowed(if *b { "true" } else { "false" }),
            Value::Nil => Cow::Borrowed("nil"),
            Value::Number(n) => Cow::Owned(n.to_string()),
            Value::Obj(obj_idx) => obj_idx.display_with(objects),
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

#[derive(Clone)]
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
