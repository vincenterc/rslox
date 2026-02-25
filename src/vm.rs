use std::{ptr::NonNull, sync::OnceLock, time::Instant};

use crate::{
    chunk::OpCode,
    compiler::{Parser, UINT8_COUNT},
    debug::trace_execution,
    object::{
        NativeFn, ObjClosure, ObjNative, ObjString, ObjType, ObjUpvalue, UpvalueState, allocate_obj,
    },
    table::{Entry, Table},
    value::Value,
};

const FRAMES_MAX: usize = 64;
const STACK_MAX: usize = FRAMES_MAX * UINT8_COUNT;

pub(crate) struct CallFrame {
    pub(crate) closure: NonNull<ObjClosure>,
    pub(crate) ip: usize,
    slots: usize,
}

impl CallFrame {
    pub(crate) fn closure(&self) -> &ObjClosure {
        unsafe { self.closure.as_ref() }
    }
}

pub(crate) struct VM {
    frames: Vec<CallFrame>,

    pub(crate) stack: Vec<Value>,
    globals: Table,
    pub(crate) strings: Table,
    open_upvalues: Vec<NonNull<ObjUpvalue>>,
}

pub(crate) enum InterpretResult {
    Ok,
    CompileError,
    RuntimeError,
}

impl VM {
    pub(crate) fn new() -> Self {
        let mut vm = Self {
            frames: Vec::with_capacity(FRAMES_MAX),
            stack: Vec::with_capacity(STACK_MAX),
            globals: Table::new(),
            strings: Table::new(),
            open_upvalues: Vec::new(),
        };

        vm.define_native("clock", clock_native);

        vm
    }

    fn reset_stack(&mut self) {
        self.stack.clear();
        self.frames.clear();
    }

    fn runtime_error(&mut self, message: &str) {
        eprintln!("{}", message);

        for frame in self.frames.iter().rev() {
            let function = frame.closure().function();
            // let instruction = frame.ip - 1;
            let instruction = frame.ip.saturating_sub(1);
            eprint!("[line {}] in ", function.chunk.lines[instruction]);
            match function.name() {
                None => eprintln!("script"),
                Some(s) => eprintln!("{}()", s.chars),
            }
        }

        self.reset_stack();
    }

    fn define_native(&mut self, name: &str, function: NativeFn) {
        let string = self.copy_string(name);
        let native = ObjNative::new(function);
        self.push(Value::from_obj(string));
        self.push(Value::from_obj(allocate_obj(native)));
        self.globals
            .set(self.stack[0].as_string_non_null(), self.stack[1].clone());
        self.pop();
        self.pop();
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

    fn call(&mut self, closure_non_null: NonNull<ObjClosure>, arg_count: usize) -> bool {
        let closure = unsafe { closure_non_null.as_ref() };
        if arg_count != closure.function().arity {
            self.runtime_error(&format!(
                "Expected {} arguments but got {}.",
                closure.function().arity,
                arg_count
            ));
            return false;
        }

        if self.frames.len() == FRAMES_MAX {
            self.runtime_error(&format!("Stack overflow."));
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
            closure: closure_non_null,
            ip: 0,
            slots,
        };
        self.frames.push(frame);
        true
    }

    fn call_value(&mut self, callee: Value, arg_count: usize) -> bool {
        match callee {
            Value::Obj(obj) => match unsafe { &obj.as_ref().typ } {
                ObjType::Closure => {
                    let closure = obj.cast::<ObjClosure>();
                    return self.call(closure, arg_count);
                }
                ObjType::Native => {
                    let native = unsafe { obj.cast::<ObjNative>().as_ref().function };
                    let result = native(arg_count, &self.stack[(self.stack.len() - arg_count)..]);
                    self.stack.truncate(self.stack.len() - arg_count - 1);
                    self.push(result);
                    true
                }
                _ => {
                    self.runtime_error(&format!("Can only call functions and classes."));
                    false
                }
            },
            _ => {
                self.runtime_error(&format!("Can only call functions and classes."));
                false
            }
        }
    }

    fn capture_upvalue(&mut self, local: usize) -> NonNull<ObjUpvalue> {
        let mut index = self.open_upvalues.len();
        for (i, upvalue_non_null) in self.open_upvalues.iter().enumerate() {
            let upvalue = unsafe { upvalue_non_null.as_ref() };
            if let UpvalueState::Open(location) = upvalue.state {
                if location == local {
                    return *upvalue_non_null;
                }

                if location < local {
                    index = i;
                    break;
                }
            }
        }

        let created_upvalue = allocate_obj(ObjUpvalue::new(local));
        self.open_upvalues.insert(index, created_upvalue);
        return created_upvalue;
    }

    fn close_upvalues(&mut self, last: usize) {
        while !self.open_upvalues.is_empty() {
            let is_closed = if let UpvalueState::Open(location) =
                unsafe { &self.open_upvalues[0].as_ref().state }
            {
                *location >= last
            } else {
                false
            };

            if !is_closed {
                break;
            }

            let mut upvalue_non_null = self.open_upvalues.remove(0);
            let upvalue = unsafe { upvalue_non_null.as_mut() };

            if let UpvalueState::Open(location) = upvalue.state {
                upvalue.state = UpvalueState::Closed(self.stack[location].clone());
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
        let result = self.take_string(chars);
        self.push(Value::from_obj(result));
    }

    fn run(&mut self) -> InterpretResult {
        loop {
            trace_execution(self);

            let instruction = {
                let frame = self.frame_mut();
                Self::read_byte(frame)
            };
            match OpCode::try_from(instruction) {
                Ok(OpCode::Constant) => {
                    let frame = self.frame_mut();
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
                    let frame = self.frame_mut();
                    let start = frame.slots;
                    let offset = Self::read_byte(frame);
                    self.push(self.stack[start + offset as usize].clone());
                }
                Ok(OpCode::SetLocal) => {
                    let frame = self.frame_mut();
                    let start = frame.slots;
                    let offset = Self::read_byte(frame);
                    self.stack[start + offset as usize] = self.peek(0);
                }
                Ok(OpCode::GetGlobal) => {
                    let frame = self.frame_mut();
                    let name = Self::read_string(frame);
                    let Some(value) = self.globals.get(name) else {
                        self.runtime_error(&format!("Undefined variable '{}'.", unsafe {
                            &name.as_ref().chars
                        }));
                        return InterpretResult::RuntimeError;
                    };
                    self.push(value);
                }
                Ok(OpCode::DefineGlobal) => {
                    let frame = self.frame_mut();
                    let name = Self::read_string(frame);
                    self.globals.set(name, self.peek(0));
                    self.pop();
                }
                Ok(OpCode::SetGlobal) => {
                    let frame = self.frame_mut();
                    let name = Self::read_string(frame);
                    if self.globals.set(name, self.peek(0)) {
                        self.globals.delete(name);
                        self.runtime_error(&format!("Undefined variable '{}'.", unsafe {
                            &name.as_ref().chars
                        }));
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::GetUpvalue) => {
                    let frame = self.frame_mut();
                    let slot = Self::read_byte(frame) as usize;
                    let upvalue_non_null = frame.closure().upvalues[slot];
                    let upvalue = unsafe { upvalue_non_null.as_ref() };
                    let value = match &upvalue.state {
                        UpvalueState::Open(location) => self.stack[*location].clone(),
                        UpvalueState::Closed(closed) => closed.clone(),
                    };
                    self.push(value);
                }
                Ok(OpCode::SetUpvalue) => {
                    let frame = self.frame_mut();
                    let slot = Self::read_byte(frame) as usize;
                    let mut upvalue_non_null = frame.closure().upvalues[slot].clone();
                    let upvalue = unsafe { upvalue_non_null.as_mut() };
                    let value = self.peek(0);
                    match &mut upvalue.state {
                        UpvalueState::Open(location) => self.stack[*location] = value,
                        UpvalueState::Closed(closed) => *closed = value,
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
                        self.runtime_error(&format!(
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
                        self.runtime_error(&format!("Operand must be a number."));
                        return InterpretResult::RuntimeError;
                    }
                    let value = self.pop().as_number();
                    self.push(Value::Number(-value));
                }
                Ok(OpCode::Print) => {
                    println!("{}", self.pop());
                }
                Ok(OpCode::Jump) => {
                    let frame = self.frame_mut();
                    let offset = Self::read_short(frame);
                    frame.ip += offset;
                }
                Ok(OpCode::JumpIfFalse) => {
                    let value = self.peek(0);
                    let frame = self.frame_mut();
                    let offset = Self::read_short(frame);
                    if Self::is_falsey(value) {
                        frame.ip += offset;
                    }
                }
                Ok(OpCode::Loop) => {
                    let frame = self.frame_mut();
                    let offset = Self::read_short(frame);
                    frame.ip -= offset;
                }
                Ok(OpCode::Call) => {
                    let frame = self.frame_mut();
                    let arg_count = Self::read_byte(frame) as usize;
                    if !self.call_value(self.peek(arg_count), arg_count) {
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::Closure) => {
                    let function = Self::read_constant(self.frame_mut()).as_function_non_null();
                    let mut closure = ObjClosure::new(function);
                    for _ in 0..closure.function().upvalue_count {
                        let (is_local, index) = {
                            let frame = self.frame_mut();
                            (Self::read_byte(frame), Self::read_byte(frame) as usize)
                        };
                        if is_local == 1 {
                            closure
                                .upvalues
                                .push(self.capture_upvalue(self.frame().slots + index));
                        } else {
                            closure
                                .upvalues
                                .push(self.frame().closure().upvalues[index]);
                        }
                    }
                    self.push(Value::from_obj(allocate_obj(closure)));
                }
                Ok(OpCode::CloseUpvalue) => {
                    self.close_upvalues(self.stack.len() - 1);
                    self.pop();
                }
                Ok(OpCode::Return) => {
                    let result = self.pop();
                    self.close_upvalues(self.frame().slots);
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
        let parser = Parser::new(source, self);
        let Some(function) = parser.compile() else {
            return InterpretResult::CompileError;
        };

        self.push(Value::from_obj(function));
        let closure = allocate_obj(ObjClosure::new(function));
        self.pop();
        self.push(Value::from_obj(closure));
        self.call(closure, 0);

        self.run()
    }

    fn read_byte(frame: &mut CallFrame) -> u8 {
        let byte = frame.closure().function().chunk.code[frame.ip];
        frame.ip += 1;
        byte
    }

    fn read_short(frame: &mut CallFrame) -> usize {
        frame.ip += 2;
        let chunk = &frame.closure().function().chunk;
        let high = chunk.code[frame.ip - 2];
        let low = chunk.code[frame.ip - 1];
        // let offset = (high as u16) << 8 | low as u16;
        // offset as usize
        u16::from_be_bytes([high, low]) as usize
    }

    fn read_constant(frame: &mut CallFrame) -> Value {
        let index = Self::read_byte(frame) as usize;
        frame.closure().function().chunk.constants.values[index].clone()
    }

    fn read_string(frame: &mut CallFrame) -> NonNull<ObjString> {
        let value = Self::read_constant(frame);
        value.as_string_non_null()
    }

    fn binary_op<F>(&mut self, op: F) -> bool
    where
        F: Fn(f64, f64) -> Value,
    {
        if !self.peek(0).is_number() || !self.peek(1).is_number() {
            self.runtime_error(&format!("Operands must be numbers."));
            return false;
        }
        let b = self.pop().as_number();
        let a = self.pop().as_number();
        self.push(op(a, b));
        return true;
    }

    #[inline]
    pub(crate) fn frame(&self) -> &CallFrame {
        self.frames.last().expect("No call frame.")
    }

    #[inline]
    fn frame_mut(&mut self) -> &mut CallFrame {
        self.frames.last_mut().expect("No call frame.")
    }

    pub(crate) fn take_string(&mut self, chars: String) -> NonNull<ObjString> {
        let hash = ObjString::hash_string(&chars);

        match self.find(&chars, hash) {
            Some(s) => s,
            None => self.allocate_string(chars, hash),
        }
    }

    pub(crate) fn copy_string(&mut self, chars: &str) -> NonNull<ObjString> {
        let hash = ObjString::hash_string(chars);

        match self.find(chars, hash) {
            Some(s) => s,
            None => self.allocate_string(chars.to_owned(), hash),
        }
    }

    fn find(&self, chars: &str, hash: u32) -> Option<NonNull<ObjString>> {
        if self.strings.count == 0 {
            return None;
        }

        let mut index = (hash as usize) % self.strings.entries.len();
        loop {
            match &self.strings.entries[index] {
                Entry::Empty => return None,
                Entry::Tombstone => {}
                Entry::Occupied { key, .. } => {
                    let s = unsafe { key.as_ref() };
                    if s.hash == hash && s.chars == chars {
                        return Some(*key);
                    }
                }
            }

            index = (index + 1) % self.strings.entries.len();
        }
    }

    fn allocate_string(&mut self, chars: String, hash: u32) -> NonNull<ObjString> {
        let string = allocate_obj(ObjString::new(chars, hash));
        self.strings.set(string, Value::Nil);
        string
    }
}

static START_TIME: OnceLock<Instant> = OnceLock::new();

fn clock_native(_arg_count: usize, _args: &[Value]) -> Value {
    let start = START_TIME.get_or_init(Instant::now);
    Value::Number(start.elapsed().as_secs_f64())
}
