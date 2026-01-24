use std::{fmt::Arguments, rc::Rc};

use crate::{
    chunk::{Chunk, OpCode},
    compiler::Parser,
    debug::trace_execution,
    object::{Obj, ObjString},
    table::{StringTable, Table},
    value::Value,
};

const STACK_MAX: usize = 256;

pub(crate) struct VM {
    pub(crate) chunk: Option<Chunk>,
    pub(crate) ip: usize,
    pub(crate) stack: Vec<Value>,
    globals: Table,
    strings: StringTable,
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
            globals: Table::new(),
            strings: StringTable::new(),
        }
    }

    fn reset_stack(&mut self) {
        self.stack.clear();
    }

    fn runtime_error(&mut self, message: Arguments) {
        eprintln!("{}", message);

        if let Some(chunk) = &self.chunk {
            let instruction = self.ip - 1;
            let line = chunk.lines[instruction];
            eprintln!("[line {}] in script", line);
        }

        self.reset_stack();
    }

    fn push(&mut self, value: Value) {
        self.stack.push(value);
    }

    fn pop(&mut self) -> Value {
        self.stack.pop().expect("Stack underflow!")
    }

    fn peek(&self, distance: usize) -> Value {
        self.stack[self.stack.len() - 1 - distance].clone()
    }

    fn is_falsey(value: Value) -> bool {
        return value.is_nil() || (value.is_bool() && !value.as_bool());
    }

    fn concatenate(&mut self) {
        let b = self.pop();
        let a = self.pop();

        let chars = format!("{}{}", a.as_cstring(), b.as_cstring());
        let result = self.strings.take(chars);
        self.push(Value::Obj(Rc::new(Obj::String(result))));
    }

    fn run(&mut self) -> InterpretResult {
        loop {
            trace_execution(self);

            let instruction = self.read_byte();
            match OpCode::try_from(instruction) {
                Ok(OpCode::Constant) => {
                    let constant = self.read_constant();
                    self.push(constant);
                }
                Ok(OpCode::Nil) => self.push(Value::Nil),
                Ok(OpCode::True) => self.push(Value::Bool(true)),
                Ok(OpCode::False) => self.push(Value::Bool(false)),
                Ok(OpCode::Pop) => {
                    self.pop();
                }
                Ok(OpCode::GetLocal) => {
                    let slot = self.read_byte();
                    self.push(self.stack[slot as usize].clone());
                }
                Ok(OpCode::SetLocal) => {
                    let slot = self.read_byte();
                    self.stack[slot as usize] = self.peek(0);
                }
                Ok(OpCode::GetGlobal) => {
                    let name = self.read_string();
                    let Some(value) = self.globals.get(&name) else {
                        self.runtime_error(format_args!("Undefined variable '{}'", name.chars));
                        return InterpretResult::RuntimeError;
                    };
                    self.push(value);
                }
                Ok(OpCode::DefineGlobal) => {
                    let name = self.read_string();
                    self.globals.set(name, self.peek(0));
                    self.pop();
                }
                Ok(OpCode::SetGlobal) => {
                    let name = self.read_string();
                    if self.globals.set(name.clone(), self.peek(0)) {
                        self.globals.delete(&name);
                        self.runtime_error(format_args!("Undefined variable '{}'.", name.chars));
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::Equal) => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(Value::Bool(a == b));
                }
                Ok(OpCode::Greater) => {
                    if !self.binary_op(|a, b| Value::Bool(a > b)) {
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::Less) => {
                    if !self.binary_op(|a, b| Value::Bool(a < b)) {
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::Add) => {
                    if self.peek(0).is_string() && self.peek(1).is_string() {
                        self.concatenate();
                    } else if self.peek(0).is_number() && self.peek(1).is_number() {
                        let b = self.pop().as_number();
                        let a = self.pop().as_number();
                        self.push(Value::Number(a + b));
                    } else {
                        self.runtime_error(format_args!(
                            "Operands must be two numbers or two strings."
                        ));
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::Subtract) => {
                    if !self.binary_op(|a, b| Value::Number(a - b)) {
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::Multiply) => {
                    if !self.binary_op(|a, b| Value::Number(a * b)) {
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::Divide) => {
                    if !self.binary_op(|a, b| Value::Number(a / b)) {
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::Not) => {
                    let value = self.pop();
                    self.push(Value::Bool(VM::is_falsey(value)));
                }
                Ok(OpCode::Negate) => {
                    if !self.peek(0).is_number() {
                        self.runtime_error(format_args!("Operand must be a number."));
                        return InterpretResult::RuntimeError;
                    }
                    let value = self.pop().as_number();
                    self.push(Value::Number(-value));
                }
                Ok(OpCode::Print) => {
                    println!("{}", self.pop());
                }
                Ok(OpCode::Jump) => {
                    let offset = self.read_short();
                    self.ip += offset;
                }
                Ok(OpCode::JumpIfFalse) => {
                    let offset = self.read_short();
                    if Self::is_falsey(self.peek(0)) {
                        self.ip += offset;
                    }
                }
                Ok(OpCode::Loop) => {
                    let offset = self.read_short();
                    self.ip -= offset;
                }
                Ok(OpCode::Return) => {
                    // Exit interpreter.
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
        let mut parser = Parser::new(source, &mut chunk, &mut self.strings);

        if !parser.compile() {
            return InterpretResult::CompileError;
        }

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
        self.get_chunk().constants.values[index].clone()
    }

    fn read_short(&mut self) -> usize {
        self.ip += 2;
        let chunk = self.get_chunk();
        let high = chunk.code[self.ip - 2];
        let low = chunk.code[self.ip - 1];
        // let offset = (high as u16) << 8 | low as u16;
        // offset as usize
        u16::from_be_bytes([high, low]) as usize
    }

    fn read_string(&mut self) -> Rc<ObjString> {
        let value = self.read_constant();
        value.as_string()
    }

    fn binary_op<F>(&mut self, op: F) -> bool
    where
        F: Fn(f64, f64) -> Value,
    {
        if !self.peek(0).is_number() || !self.peek(1).is_number() {
            self.runtime_error(format_args!("Operands must be numbers."));
            return false;
        }
        let b = self.pop().as_number();
        let a = self.pop().as_number();
        self.push(op(a, b));
        return true;
    }

    pub(crate) fn get_chunk(&self) -> &Chunk {
        self.chunk.as_ref().expect("No chunk loaded!")
    }
}
