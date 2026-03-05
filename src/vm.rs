use std::{sync::OnceLock, time::Instant};

use crate::{
    chunk::OpCode,
    compiler::{Parser, UINT8_COUNT},
    debug::trace_execution,
    object::{
        NativeFn, Obj, ObjClosure, ObjIdx, ObjNative, ObjSlot, ObjString, ObjUpvalue, UpvalueState,
    },
    table::{Entry, Table},
    value::Value,
};

const FRAMES_MAX: usize = 64;
const STACK_MAX: usize = FRAMES_MAX * UINT8_COUNT;

pub(crate) struct CallFrame {
    pub(crate) closure: ObjIdx,
    pub(crate) ip: usize,
    slots: usize,
}

pub(crate) struct VM {
    frames: Vec<CallFrame>,

    pub(crate) stack: Vec<Value>,
    globals: Table,
    pub(crate) strings: Table,
    open_upvalues: Vec<ObjIdx>,

    pub(crate) objects: Vec<Option<ObjSlot>>,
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
            objects: vec![None],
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
            let function = frame
                .closure
                .as_closure(&self.objects)
                .function
                .as_function(&self.objects);
            // let instruction = frame.ip - 1;
            let instruction = frame.ip.saturating_sub(1);
            eprint!("[line {}] in ", function.chunk.lines[instruction]);
            match &function.name {
                None => eprintln!("script"),
                Some(s) => eprintln!("{}()", s.as_cstring(&self.objects)),
            }
        }

        self.reset_stack();
    }

    fn define_native(&mut self, name: &str, function: NativeFn) {
        let string_idx = self.copy_string(name);
        let native = ObjNative::new(function);
        let native_idx = self.allocate_obj(ObjSlot::new(Obj::Native(native)));
        self.push(Value::Obj(string_idx));
        self.push(Value::Obj(native_idx));
        let string_idx = self.stack[0].as_obj_idx();
        let string_hash = string_idx.as_string(&self.objects).hash;
        self.globals
            .set(string_idx, self.stack[1].clone(), string_hash);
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

    fn call(&mut self, closure: ObjIdx, arg_count: usize) -> bool {
        let arity = closure
            .as_closure(&self.objects)
            .function
            .as_function(&self.objects)
            .arity;
        if arg_count != arity {
            self.runtime_error(&format!(
                "Expected {} arguments but got {}.",
                arity, arg_count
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
            closure,
            ip: 0,
            slots,
        };
        self.frames.push(frame);
        true
    }

    fn call_value(&mut self, callee: Value, arg_count: usize) -> bool {
        match callee {
            Value::Obj(obj_idx) => match &obj_idx.as_obj_slot(&self.objects).obj {
                Obj::Closure(_) => {
                    return self.call(obj_idx, arg_count);
                }
                Obj::Native(n) => {
                    let native = n.function;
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

    fn capture_upvalue(&mut self, local: usize) -> ObjIdx {
        let mut index = self.open_upvalues.len();
        for (i, upvalue_idx) in self.open_upvalues.iter().enumerate() {
            let upvalue = upvalue_idx.as_upvalue(&self.objects);
            if let UpvalueState::Open(location) = upvalue.state {
                if location == local {
                    return *upvalue_idx;
                }

                if location < local {
                    index = i;
                    break;
                }
            }
        }

        let created_upvalue_idx =
            self.allocate_obj(ObjSlot::new(Obj::Upvalue(ObjUpvalue::new(local))));
        self.open_upvalues.insert(index, created_upvalue_idx);
        return created_upvalue_idx;
    }

    fn close_upvalues(&mut self, last: usize) {
        while !self.open_upvalues.is_empty() {
            let is_closed = if let UpvalueState::Open(location) =
                self.open_upvalues[0].as_upvalue(&self.objects).state
            {
                location >= last
            } else {
                false
            };

            if !is_closed {
                break;
            }

            let upvalue_idx = self.open_upvalues.remove(0);
            let upvalue = upvalue_idx.as_upvalue_mut(&mut self.objects);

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

        let chars = format!(
            "{}{}",
            a.as_obj_idx().as_cstring(&self.objects),
            b.as_obj_idx().as_cstring(&self.objects)
        );
        let result = self.take_string(chars);
        self.push(Value::Obj(result));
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
                    let slot_offset = self.read_byte() as usize;
                    let slot_start = self.frame().slots;
                    self.push(self.stack[slot_start + slot_offset].clone());
                }
                Ok(OpCode::SetLocal) => {
                    let slot_offset = self.read_byte() as usize;
                    let slot_start = self.frame().slots;
                    self.stack[slot_start + slot_offset] = self.peek(0);
                }
                Ok(OpCode::GetGlobal) => {
                    let name_idx = self.read_string();
                    let name = name_idx.as_string(&self.objects);
                    let Some(value) = self.globals.get(name_idx, name.hash) else {
                        self.runtime_error(&format!("Undefined variable '{}'.", name.chars));
                        return InterpretResult::RuntimeError;
                    };
                    self.push(value);
                }
                Ok(OpCode::DefineGlobal) => {
                    let name_idx = self.read_string();
                    let name_hash = name_idx.as_string(&self.objects).hash;
                    self.globals.set(name_idx, self.peek(0), name_hash);
                    self.pop();
                }
                Ok(OpCode::SetGlobal) => {
                    let name_idx = self.read_string();
                    let name = name_idx.as_string(&self.objects);
                    if self.globals.set(name_idx, self.peek(0), name.hash) {
                        self.globals.delete(name_idx, name.hash);
                        self.runtime_error(&format!("Undefined variable '{}'.", name.chars));
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::GetUpvalue) => {
                    let slot = self.read_byte() as usize;
                    let upvalue_idx = self.frame().closure.as_closure(&self.objects).upvalues[slot];
                    let upvalue = upvalue_idx.as_upvalue(&self.objects);
                    let value = match &upvalue.state {
                        UpvalueState::Open(location) => self.stack[*location].clone(),
                        UpvalueState::Closed(closed) => closed.clone(),
                    };
                    self.push(value);
                }
                Ok(OpCode::SetUpvalue) => {
                    let slot = self.read_byte() as usize;
                    let value = self.peek(0);
                    let upvalue_idx = self.frame().closure.as_closure(&self.objects).upvalues[slot];
                    let upvalue = upvalue_idx.as_upvalue_mut(&mut self.objects);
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
                    if self.peek(0).is_string(&self.objects)
                        && self.peek(1).is_string(&self.objects)
                    {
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
                    println!("{}", self.pop().display_with(&self.objects));
                }
                Ok(OpCode::Jump) => {
                    let offset = self.read_short();
                    let frame = self.frame_mut();
                    frame.ip += offset;
                }
                Ok(OpCode::JumpIfFalse) => {
                    let value = self.peek(0);
                    let offset = self.read_short();
                    let frame = self.frame_mut();
                    if Self::is_falsey(value) {
                        frame.ip += offset;
                    }
                }
                Ok(OpCode::Loop) => {
                    let offset = self.read_short();
                    let frame = self.frame_mut();
                    frame.ip -= offset;
                }
                Ok(OpCode::Call) => {
                    let arg_count = self.read_byte() as usize;
                    if !self.call_value(self.peek(arg_count), arg_count) {
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::Closure) => {
                    let function = self.read_constant().as_obj_idx();
                    let mut closure = ObjClosure::new(function);
                    for _ in 0..closure.function.as_function(&self.objects).upvalue_count {
                        let (is_local, index) = { (self.read_byte(), self.read_byte() as usize) };
                        if is_local == 1 {
                            closure
                                .upvalues
                                .push(self.capture_upvalue(self.frame().slots + index));
                        } else {
                            closure.upvalues.push(
                                self.frame().closure.as_closure(&self.objects).upvalues[index],
                            );
                        }
                    }
                    let closure_idx = self.allocate_obj(ObjSlot::new(Obj::Closure(closure)));
                    self.push(Value::Obj(closure_idx));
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

        let function_idx = self.allocate_obj(ObjSlot::new(Obj::Function(function)));
        self.push(Value::Obj(function_idx));
        let closure = ObjClosure::new(function_idx);
        let closure_idx = self.allocate_obj(ObjSlot::new(Obj::Closure(closure)));
        self.pop();
        self.push(Value::Obj(closure_idx));
        self.call(closure_idx, 0);

        self.run()
    }

    fn read_byte(&mut self) -> u8 {
        let frame = self.frame_mut();
        let ip = frame.ip;
        frame.ip += 1;
        let byte = frame
            .closure
            .as_closure(&self.objects)
            .function
            .as_function(&self.objects)
            .chunk
            .code[ip];
        byte
    }

    fn read_short(&mut self) -> usize {
        let frame = self.frame_mut();
        frame.ip += 2;
        let ip = frame.ip;
        let chunk = &frame
            .closure
            .as_closure(&self.objects)
            .function
            .as_function(&self.objects)
            .chunk;
        let high = chunk.code[ip - 2];
        let low = chunk.code[ip - 1];
        // let offset = (high as u16) << 8 | low as u16;
        // offset as usize
        u16::from_be_bytes([high, low]) as usize
    }

    fn read_constant(&mut self) -> Value {
        let index = self.read_byte() as usize;
        self.frame()
            .closure
            .as_closure(&self.objects)
            .function
            .as_function(&self.objects)
            .chunk
            .constants
            .values[index]
            .clone()
    }

    fn read_string(&mut self) -> ObjIdx {
        let value = self.read_constant();
        value.as_obj_idx()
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

    pub(crate) fn take_string(&mut self, chars: String) -> ObjIdx {
        let hash = ObjString::hash_string(&chars);

        match self.find(&chars, hash) {
            Some(s) => s,
            None => self.allocate_string(chars, hash),
        }
    }

    pub(crate) fn copy_string(&mut self, chars: &str) -> ObjIdx {
        let hash = ObjString::hash_string(chars);

        match self.find(chars, hash) {
            Some(s) => s,
            None => self.allocate_string(chars.to_owned(), hash),
        }
    }

    fn find(&self, chars: &str, hash: u32) -> Option<ObjIdx> {
        if self.strings.count == 0 {
            return None;
        }

        let mut index = (hash as usize) % self.strings.entries.len();
        loop {
            match &self.strings.entries[index] {
                Entry::Empty => return None,
                Entry::Tombstone => {}
                Entry::Occupied { key, .. } => {
                    if key.as_string(&self.objects).hash == hash
                        && key.as_cstring(&self.objects) == chars
                    {
                        return Some(*key);
                    }
                }
            }

            index = (index + 1) % self.strings.entries.len();
        }
    }

    pub(crate) fn allocate_obj(&mut self, obj: ObjSlot) -> ObjIdx {
        let idx = self.objects.len();
        self.objects.push(Some(obj));
        idx.into()
    }

    fn allocate_string(&mut self, chars: String, hash: u32) -> ObjIdx {
        let string_idx = self.allocate_obj(ObjSlot::new(Obj::String(ObjString::new(chars, hash))));
        self.strings.set(string_idx, Value::Nil, hash);
        string_idx
    }
}

static START_TIME: OnceLock<Instant> = OnceLock::new();

fn clock_native(_arg_count: usize, _args: &[Value]) -> Value {
    let start = START_TIME.get_or_init(Instant::now);
    Value::Number(start.elapsed().as_secs_f64())
}
