use std::{fmt::Arguments, rc::Rc};

use crate::{
    chunk::OpCode,
    compiler::{Parser, UINT8_COUNT},
    debug::trace_execution,
    object::{Obj, ObjFunction, ObjString},
    table::{StringTable, Table},
    value::Value,
};

const FRAMES_MAX: usize = 64;
const STACK_MAX: usize = FRAMES_MAX * UINT8_COUNT;

pub(crate) struct CallFrame {
    pub(crate) function: Rc<ObjFunction>,
    pub(crate) ip: usize,
    slots: usize,
}

pub(crate) struct VM {
    frames: Vec<CallFrame>,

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
            frames: Vec::with_capacity(FRAMES_MAX),
            stack: Vec::with_capacity(STACK_MAX),
            globals: Table::new(),
            strings: StringTable::new(),
        }
    }

    fn reset_stack(&mut self) {
        self.stack.clear();
        self.frames.clear();
    }

    fn runtime_error(&mut self, message: Arguments) {
        //TODO Arguments -> &str
        eprintln!("{}", message);

        for frame in self.frames.iter().rev() {
            let function = &frame.function;
            // let instruction = frame.ip - 1;
            let instruction = frame.ip.saturating_sub(1);
            eprint!("[line {}] in ", function.chunk.lines[instruction]);
            match &function.name {
                None => eprintln!("script"),
                Some(s) => eprintln!("{}()", s.chars),
            }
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

    fn call(&mut self, function: Rc<ObjFunction>, arg_count: usize) -> bool {
        if arg_count != function.arity {
            self.runtime_error(format_args!(
                "Expected {} arguments but got {}.",
                function.arity, arg_count
            ));
            return false;
        }

        if self.frames.len() == FRAMES_MAX {
            self.runtime_error(format_args!("Stack overflow."));
            return false;
        }

        // let slots = self.stack.len() - 1 - arg_count;
        let slots = self
            .stack
            .len()
            .checked_sub(1)
            .and_then(|s| s.checked_sub(arg_count))
            .expect("Stack underflow: not enough values on stack for call.");
        let frame = CallFrame {
            function,
            ip: 0,
            slots,
        };
        self.frames.push(frame);
        true
    }

    fn call_value(&mut self, callee: Value, arg_count: usize) -> bool {
        match callee {
            Value::Obj(obj) => match obj.as_ref() {
                Obj::Function(function) => {
                    return self.call(function.clone(), arg_count);
                }
                _ => {
                    self.runtime_error(format_args!("Can only call functions and classes."));
                    false
                }
            },
            _ => {
                self.runtime_error(format_args!("Can only call functions and classes."));
                false
            }
        }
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

            let instruction = {
                let frame = self.get_frame();
                Self::read_byte(frame)
            };
            match OpCode::try_from(instruction) {
                Ok(OpCode::Constant) => {
                    let frame = self.get_frame();
                    let constant = Self::read_constant(frame);
                    self.push(constant);
                }
                Ok(OpCode::Nil) => self.push(Value::Nil),
                Ok(OpCode::True) => self.push(Value::Bool(true)),
                Ok(OpCode::False) => self.push(Value::Bool(false)),
                Ok(OpCode::Pop) => {
                    self.pop();
                }
                Ok(OpCode::GetLocal) => {
                    let frame = self.get_frame();
                    let start = frame.slots;
                    let offset = Self::read_byte(frame);
                    self.push(self.stack[start + offset as usize].clone());
                }
                Ok(OpCode::SetLocal) => {
                    let frame = self.get_frame();
                    let start = frame.slots;
                    let offset = Self::read_byte(frame);
                    self.stack[start + offset as usize] = self.peek(0);
                }
                Ok(OpCode::GetGlobal) => {
                    let frame = self.get_frame();
                    let name = Self::read_string(frame);
                    let Some(value) = self.globals.get(&name) else {
                        self.runtime_error(format_args!("Undefined variable '{}'.", name.chars));
                        return InterpretResult::RuntimeError;
                    };
                    self.push(value);
                }
                Ok(OpCode::DefineGlobal) => {
                    let frame = self.get_frame();
                    let name = Self::read_string(frame);
                    self.globals.set(name, self.peek(0));
                    self.pop();
                }
                Ok(OpCode::SetGlobal) => {
                    let frame = self.get_frame();
                    let name = Self::read_string(frame);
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
                    let frame = self.get_frame();
                    let offset = Self::read_short(frame);
                    frame.ip += offset;
                }
                Ok(OpCode::JumpIfFalse) => {
                    let value = self.peek(0);
                    let frame = self.get_frame();
                    let offset = Self::read_short(frame);
                    if Self::is_falsey(value) {
                        frame.ip += offset;
                    }
                }
                Ok(OpCode::Loop) => {
                    let frame = self.get_frame();
                    let offset = Self::read_short(frame);
                    frame.ip -= offset;
                }
                Ok(OpCode::Call) => {
                    let frame = self.get_frame();
                    let arg_count = Self::read_byte(frame) as usize;
                    if !self.call_value(self.peek(arg_count), arg_count) {
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::Return) => {
                    let result = self.pop();
                    let frame = self.frames.pop().expect("No frame to return from.");
                    if self.frames.is_empty() {
                        self.pop();
                        return InterpretResult::Ok;
                    }

                    self.stack.truncate(frame.slots);
                    self.push(result);
                }
                Err(_) => {
                    todo!()
                }
            }
        }
    }

    pub(crate) fn interpret(&mut self, source: &str) -> InterpretResult {
        let parser = Parser::new(source, &mut self.strings);
        let Some(function) = parser.compile() else {
            return InterpretResult::CompileError;
        };

        self.push(Value::Obj(Rc::new(Obj::Function(function.clone()))));
        self.call(function, 0);

        self.run()
    }

    fn read_byte(frame: &mut CallFrame) -> u8 {
        let byte = frame.function.chunk.code[frame.ip];
        frame.ip += 1;
        byte
    }

    fn read_short(frame: &mut CallFrame) -> usize {
        frame.ip += 2;
        let chunk = &frame.function.chunk;
        let high = chunk.code[frame.ip - 2];
        let low = chunk.code[frame.ip - 1];
        // let offset = (high as u16) << 8 | low as u16;
        // offset as usize
        u16::from_be_bytes([high, low]) as usize
    }

    fn read_constant(frame: &mut CallFrame) -> Value {
        let index = Self::read_byte(frame) as usize;
        frame.function.chunk.constants.values[index].clone()
    }

    fn read_string(frame: &mut CallFrame) -> Rc<ObjString> {
        let value = Self::read_constant(frame);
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

    #[inline]
    pub(crate) fn get_frame(&mut self) -> &mut CallFrame {
        self.frames.last_mut().expect("No call frame.")
    }
}
