use num_enum::{IntoPrimitive, TryFromPrimitive};

use crate::value::{Value, ValueArray};

#[repr(u8)]
#[derive(IntoPrimitive, TryFromPrimitive)]
pub enum OpCode {
    Constants,
    Return,
}

pub struct Chunk {
    pub code: Vec<u8>,
    pub constants: ValueArray,
}

impl Chunk {
    pub fn new() -> Self {
        Self {
            code: Vec::new(),
            constants: ValueArray::new(),
        }
    }

    pub fn write(&mut self, byte: u8) {
        self.code.push(byte);
    }

    pub fn add_constant(&mut self, value: Value) -> usize {
        self.constants.write(value);
        self.constants.values.len() - 1
    }
}
