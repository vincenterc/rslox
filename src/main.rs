use std::env;

mod chunk;
mod debug;

use crate::chunk::{Chunk, OpCode};
use crate::debug::disassemble_chunk;

fn main() {
    let _args: Vec<String> = env::args().collect();
    let mut chunk = Chunk::new();
    chunk.write(OpCode::Return.into());

    disassemble_chunk(&chunk, "test chunk");
}
