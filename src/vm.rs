use crate::{
    chunk::{Chunk, OpCode},
    compiler::Parser,
    debug::debug_trace_execution,
    value::Value,
};

const STACK_MAX: usize = 256;

pub(crate) struct VM {
    pub(crate) chunk: Option<Chunk>,
    pub(crate) ip: usize,
    pub(crate) stack: Vec<Value>,
}

pub(crate) enum InterpretResult {
    Ok,
    CompileError,
    RuntimeError,
}

impl VM {
    pub(crate) fn new() -> Self {
        Self {
            chunk: None,
            ip: 0,
            stack: Vec::with_capacity(STACK_MAX),
        }
    }

    fn push(&mut self, value: Value) {
        self.stack.push(value);
    }

    fn pop(&mut self) -> Value {
        self.stack.pop().expect("Stack underflow!")
    }

    fn run(&mut self) -> InterpretResult {
        loop {
            debug_trace_execution(self);

            let instruction = self.read_byte();
            match OpCode::try_from(instruction) {
                Ok(OpCode::Constants) => {
                    let constant = self.read_constant();
                    self.push(constant);
                }
                Ok(OpCode::Add) => self.binary_op(|a, b| a + b),
                Ok(OpCode::Subtract) => self.binary_op(|a, b| a - b),
                Ok(OpCode::Multiply) => self.binary_op(|a, b| a * b),
                Ok(OpCode::Divide) => self.binary_op(|a, b| a / b),
                Ok(OpCode::Negate) => {
                    let value = self.pop();
                    self.push(-value);
                }
                Ok(OpCode::Return) => {
                    println!("{}", self.pop());
                    return InterpretResult::Ok;
                }
                Err(_) => {
                    todo!()
                }
            }
        }
    }

    pub(crate) fn interpret(&mut self, source: &str) -> InterpretResult {
        let mut chunk = Chunk::new();
        let mut parser = Parser::new(source, &mut chunk);

        if !parser.compile() {
            return InterpretResult::CompileError;
        }

        self.chunk = Some(chunk);

        self.run()
    }

    fn read_byte(&mut self) -> u8 {
        let byte = self.get_chunk().code[self.ip];
        self.ip += 1;
        byte
    }

    fn read_constant(&mut self) -> Value {
        let index = self.read_byte() as usize;
        self.get_chunk().constants.values[index]
    }

    fn binary_op<F>(&mut self, op: F)
    where
        F: Fn(Value, Value) -> Value,
    {
        let b = self.pop();
        let a = self.pop();
        self.push(op(a, b));
    }

    pub(crate) fn get_chunk(&self) -> &Chunk {
        self.chunk.as_ref().expect("No chunk loaded!")
    }
}
