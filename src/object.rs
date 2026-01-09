use core::fmt;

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

pub(crate) struct ObjString {
    pub(crate) chars: String,
}

impl ObjString {
    pub(crate) fn new(chars: String) -> Self {
        Self { chars }
    }
}
