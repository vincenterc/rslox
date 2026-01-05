use std::fmt;

#[derive(Clone, Copy)]
pub(crate) enum Value {
    Bool(bool),
    Nil,
    Number(f64),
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
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Bool(b) => write!(f, "{}", b),
            Value::Nil => write!(f, "nil"),
            Value::Number(n) => write!(f, "{}", n),
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Nil, Value::Nil) => true,
            (Value::Number(a), Value::Number(b)) => a == b,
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
