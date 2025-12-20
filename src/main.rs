use std::env;

mod chunk;
mod debug;
mod value;

use crate::chunk::{Chunk, OpCode};
use crate::debug::disassemble_chunk;

fn main() {
    let _args: Vec<String> = env::args().collect();
    let mut chunk = Chunk::new();

    let constant = chunk.add_constant(1.2);
    assert!(constant <= u8::MAX as usize); // TODO
    chunk.write(OpCode::Constants.into(), 123);
    chunk.write(constant as u8, 123);

    chunk.write(OpCode::Return.into(), 123);

    disassemble_chunk(&chunk, "test chunk");
}
