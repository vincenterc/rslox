use crate::{
    chunk::{Chunk, OpCode},
    debug::debug_trace_execution,
    value::Value,
};

pub(crate) struct VM {
    pub(crate) chunk: Option<Chunk>,
    pub(crate) ip: usize,
}

pub(crate) enum InterpretResult {
    Ok,
    CompileError,
    RuntimeError,
}

impl VM {
    pub(crate) fn new() -> Self {
        Self { chunk: None, ip: 0 }
    }

    fn run(&mut self) -> InterpretResult {
        loop {
            debug_trace_execution(self);

            let instruction = self.read_byte();
            match OpCode::try_from(instruction) {
                Ok(OpCode::Constants) => {
                    let constant = self.read_constant();
                    println!("{constant}");
                    return InterpretResult::Ok;
                }
                Ok(OpCode::Return) => {
                    return InterpretResult::Ok;
                }
                Err(_) => {
                    return InterpretResult::RuntimeError;
                }
            }
        }
    }

    pub(crate) fn interpret(&mut self, chunk: Chunk) -> InterpretResult {
        self.chunk = Some(chunk);
        self.ip = 0;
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

    pub(crate) fn get_chunk(&self) -> &Chunk {
        self.chunk.as_ref().expect("No chunk loaded!")
    }
}
