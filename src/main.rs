use std::env;

mod chunk;
mod debug;
mod value;
mod vm;

use crate::chunk::{Chunk, OpCode};
use crate::debug::disassemble_chunk;
use crate::vm::VM;

fn main() {
    let _args: Vec<String> = env::args().collect();

    let mut vm = VM::new();

    let mut chunk = Chunk::new();

    let mut constant = chunk.add_constant(1.2);
    assert!(constant <= u8::MAX as usize); // TODO
    chunk.write(OpCode::Constants.into(), 123);
    chunk.write(constant as u8, 123);

    constant = chunk.add_constant(3.4);
    chunk.write(OpCode::Constants.into(), 123);
    chunk.write(constant as u8, 123);

    chunk.write(OpCode::Add.into(), 123);

    constant = chunk.add_constant(5.6);
    chunk.write(OpCode::Constants.into(), 123);
    chunk.write(constant as u8, 123);

    chunk.write(OpCode::Divide.into(), 123);
    chunk.write(OpCode::Negate.into(), 123);

    chunk.write(OpCode::Return.into(), 123);

    disassemble_chunk(&chunk, "test chunk");
    vm.interpret(chunk);
}
