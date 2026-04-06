use std::{sync::OnceLock, time::Instant};

use crate::{
    chunk::OpCode,
    compiler::{Compiler, Parser, UINT8_COUNT},
    debug::trace_execution,
    object::{
        NativeFn, Obj, ObjBoundMethod, ObjClass, ObjClosure, ObjIdx, ObjInstance, ObjNative,
        ObjSlot, ObjString, ObjUpvalue, UpvalueState,
    },
    table::{Entry, Table},
    value::{Value, ValueArray},
};

const FRAMES_MAX: usize = 64;
const STACK_MAX: usize = FRAMES_MAX * UINT8_COUNT;

const INITIAL_GC: usize = 1024 * 1024;
const GC_GROW_FACTOR: usize = 2;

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
    pub(crate) init_string: Option<ObjIdx>,
    open_upvalues: Vec<ObjIdx>,

    bytes_allocated: usize,
    next_gc: usize,
    pub(crate) objects: Vec<Option<ObjSlot>>,
    free_slots: Vec<usize>,
    gray_stack: Vec<ObjIdx>,

    pub(crate) compilers: Vec<Compiler>,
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
            init_string: None,
            open_upvalues: Vec::new(),
            bytes_allocated: 0,
            next_gc: INITIAL_GC,
            objects: vec![None],
            free_slots: Vec::new(),
            gray_stack: Vec::new(),
            compilers: Vec::new(),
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
        self.push(Value::Obj(string_idx));
        let native = ObjNative::new(function);
        let native_idx = self.allocate_obj(Obj::Native(native));
        self.push(Value::Obj(native_idx));
        let string_idx = self.stack[0].as_obj_idx();
        let string_hash = string_idx.as_string(&self.objects).hash;
        self.globals.set(string_idx, self.stack[1], string_hash);
        self.pop();
        self.pop();
    }

    pub(crate) fn push(&mut self, value: Value) {
        self.stack.push(value);
    }

    pub(crate) fn pop(&mut self) -> Value {
        self.stack.pop().expect("Stack underflow!")
    }

    fn peek(&self, distance: usize) -> Value {
        self.stack[self.stack.len() - 1 - distance]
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
            self.runtime_error("Stack overflow.");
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
                Obj::BoundMethod(b) => {
                    let stack_len = self.stack.len();
                    self.stack[stack_len - arg_count - 1] = b.receiver;
                    self.call(b.method, arg_count)
                }
                Obj::Class(c) => {
                    let init_string_idx = self.init_string.expect("Init string should not be None");
                    let init_string_hash = init_string_idx.as_string(&self.objects).hash;
                    let initializer = c.methods.get(init_string_idx, init_string_hash);
                    let stack_len = self.stack.len();
                    self.stack[stack_len - arg_count - 1] =
                        Value::Obj(self.allocate_obj(Obj::Instance(ObjInstance::new(obj_idx))));
                    if let Some(Value::Obj(initializer_idx)) = initializer {
                        return self.call(initializer_idx, arg_count);
                    } else if arg_count != 0 {
                        self.runtime_error(&format!("Expected 0 arguments but got {}.", arg_count));
                        return false;
                    }
                    true
                }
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
                    self.runtime_error("Can only call functions and classes.");
                    false
                }
            },
            _ => {
                self.runtime_error("Can only call functions and classes.");
                false
            }
        }
    }

    fn invoke_from_class(&mut self, class: ObjIdx, name: ObjIdx, arg_count: usize) -> bool {
        let name_hash = name.as_string(&self.objects).hash;
        if let Some(Value::Obj(method_idx)) =
            class.as_class(&self.objects).methods.get(name, name_hash)
        {
            return self.call(method_idx, arg_count);
        } else {
            self.runtime_error(&format!(
                "Undefined property '{}'.",
                name.as_cstring(&self.objects),
            ));
            return false;
        }
    }

    fn invoke(&mut self, name: ObjIdx, arg_count: usize) -> bool {
        let receiver = self.peek(arg_count);

        if !receiver.is_instance(&self.objects) {
            self.runtime_error("Only instances have methods.");
            return false;
        }

        let instance = receiver.as_instance(&self.objects);

        let name_hash = name.as_string(&self.objects).hash;
        if let Some(value) = instance.fields.get(name, name_hash) {
            let stack_len = self.stack.len();
            self.stack[stack_len - arg_count - 1] = value;
            return self.call_value(value, arg_count);
        }

        return self.invoke_from_class(instance.class, name, arg_count);
    }

    fn bind_method(&mut self, class_idx: ObjIdx, name_idx: ObjIdx) -> bool {
        let name_hash = name_idx.as_string(&self.objects).hash;
        let method = class_idx
            .as_class(&self.objects)
            .methods
            .get(name_idx, name_hash);
        if let Some(Value::Obj(method_idx)) = method {
            let bound = self.allocate_obj(Obj::BoundMethod(ObjBoundMethod::new(
                self.peek(0),
                method_idx,
            )));
            self.pop();
            self.push(Value::Obj(bound));
            return true;
        } else {
            self.runtime_error(&format!(
                "Undefined property '{}'.",
                name_idx.as_cstring(&self.objects)
            ));
            return false;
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

        let created_upvalue_idx = self.allocate_obj(Obj::Upvalue(ObjUpvalue::new(local)));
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
                upvalue.state = UpvalueState::Closed(self.stack[location]);
            }
        }
    }

    fn define_method(&mut self, name: ObjIdx) {
        let name_hash = name.as_string(&self.objects).hash;
        let method = self.peek(0);
        let class = self.peek(1).as_class_mut(&mut self.objects);
        class.methods.set(name, method, name_hash);
        self.pop();
    }

    fn is_falsey(value: Value) -> bool {
        return value.is_nil() || (value.is_bool() && !value.as_bool());
    }

    fn concatenate(&mut self) {
        let b = self.peek(0);
        let a = self.peek(1);

        let chars = format!(
            "{}{}",
            a.as_obj_idx().as_cstring(&self.objects),
            b.as_obj_idx().as_cstring(&self.objects)
        );
        let result = self.take_string(chars);
        self.pop();
        self.pop();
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
                    self.push(self.stack[slot_start + slot_offset]);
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
                        UpvalueState::Open(location) => self.stack[*location],
                        UpvalueState::Closed(closed) => *closed,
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
                Ok(OpCode::GetProperty) => {
                    if !self.peek(0).is_instance(&self.objects) {
                        self.runtime_error("Only instances have properties.");
                        return InterpretResult::RuntimeError;
                    }

                    let name_idx = self.read_string();
                    let name_hash = name_idx.as_string(&self.objects).hash;
                    let instance = self.peek(0).as_instance(&self.objects);
                    if let Some(value) = instance.fields.get(name_idx, name_hash) {
                        self.pop();
                        self.push(value);
                    } else if !self.bind_method(instance.class, name_idx) {
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::SetProperty) => {
                    if !self.peek(1).is_instance(&self.objects) {
                        self.runtime_error("Only instances have fields.");
                        return InterpretResult::RuntimeError;
                    }

                    let key_idx = self.read_string();
                    let key_hash = key_idx.as_string(&self.objects).hash;
                    let value = self.peek(0);
                    let instance = self.peek(1).as_instance_mut(&mut self.objects);
                    instance.fields.set(key_idx, value, key_hash);
                    let value = self.pop();
                    self.pop();
                    self.push(value);
                }
                Ok(OpCode::GetSuper) => {
                    let name = self.read_string();
                    let superclass = self.pop().as_obj_idx();
                    if !self.bind_method(superclass, name) {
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
                    if self.peek(0).is_string(&self.objects)
                        && self.peek(1).is_string(&self.objects)
                    {
                        self.concatenate();
                    } else if self.peek(0).is_number() && self.peek(1).is_number() {
                        let b = self.pop().as_number();
                        let a = self.pop().as_number();
                        self.push(Value::Number(a + b));
                    } else {
                        self.runtime_error("Operands must be two numbers or two strings.");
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
                        self.runtime_error("Operand must be a number.");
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
                Ok(OpCode::Invoke) => {
                    let method = self.read_string();
                    let arg_count = self.read_byte() as usize;
                    if !self.invoke(method, arg_count) {
                        return InterpretResult::RuntimeError;
                    }
                }
                Ok(OpCode::SuperInvoke) => {
                    let method = self.read_string();
                    let arg_count = self.read_byte() as usize;
                    let superclass = self.pop().as_obj_idx();
                    if !self.invoke_from_class(superclass, method, arg_count) {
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
                    let closure_idx = self.allocate_obj(Obj::Closure(closure));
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
                Ok(OpCode::Class) => {
                    let name_idx = self.read_string();
                    let class_idx = self.allocate_obj(Obj::Class(ObjClass::new(name_idx)));
                    self.push(Value::Obj(class_idx));
                }
                Ok(OpCode::Inherit) => {
                    let superclass = self.peek(1);
                    if !superclass.is_class(&self.objects) {
                        self.runtime_error("Superclass must be a class.");
                        return InterpretResult::RuntimeError;
                    }

                    let kv_pairs_to_add = superclass
                        .as_class(&self.objects)
                        .methods
                        .entries
                        .iter()
                        .filter_map(|entry| match entry {
                            Entry::Occupied { key, value } => Some((*key, *value)),
                            _ => None,
                        })
                        .collect();
                    let subclass = self.peek(0).as_class_mut(&mut self.objects);
                    subclass.methods.add_all(kv_pairs_to_add);
                    self.pop();
                }
                Ok(OpCode::Method) => {
                    let name_idx = self.read_string();
                    self.define_method(name_idx);
                }
                Err(_) => {
                    todo!()
                }
            }
        }
    }

    pub(crate) fn interpret(&mut self, source: &str) -> InterpretResult {
        let parser = Parser::new(source, self);
        let Some(function_idx) = parser.compile() else {
            return InterpretResult::CompileError;
        };

        self.push(Value::Obj(function_idx));
        let closure = ObjClosure::new(function_idx);
        let closure_idx = self.allocate_obj(Obj::Closure(closure));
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
            self.runtime_error("Operands must be numbers.");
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

        let mut index = (hash as usize) & (self.strings.entries.len() - 1);
        loop {
            match &self.strings.entries[index] {
                Entry::Empty => return None,
                Entry::Tombstone => {}
                Entry::Occupied { key, .. } => {
                    if key.hash == hash && key.idx.as_cstring(&self.objects) == chars {
                        return Some(key.idx);
                    }
                }
            }

            index = (index + 1) & (self.strings.entries.len() - 1);
        }
    }

    pub(crate) fn allocate_obj(&mut self, obj: Obj) -> ObjIdx {
        #[cfg(feature = "debug_log_gc")]
        let obj_type = obj.type_name();

        let obj_slot = ObjSlot::new(obj);
        let size = Self::size_of(&obj_slot);
        self.bytes_allocated += size;

        #[cfg(feature = "debug_stress_gc")]
        self.collect_garbage();

        if self.bytes_allocated > self.next_gc {
            self.collect_garbage();
        }

        let idx = if let Some(i) = self.free_slots.pop() {
            self.objects[i] = Some(obj_slot);
            i
        } else {
            let i = self.objects.len();
            self.objects.push(Some(obj_slot));
            i
        };

        #[cfg(feature = "debug_log_gc")]
        println!("Index {} allocate {} for {}", idx, size, obj_type);

        idx.into()
    }

    fn allocate_string(&mut self, chars: String, hash: u32) -> ObjIdx {
        let string_idx = self.allocate_obj(Obj::String(ObjString::new(chars, hash)));
        self.strings.set(string_idx, Value::Nil, hash);
        string_idx
    }

    fn mark_object(&mut self, obj_idx: ObjIdx) {
        let Some(Some(obj_slot)) = self.objects.get_mut(usize::from(obj_idx)) else {
            return;
        };
        if obj_slot.is_marked {
            return;
        }

        obj_slot.is_marked = true;

        #[cfg(feature = "debug_log_gc")]
        println!(
            "Index {} mark {}",
            usize::from(obj_idx),
            obj_idx.display_with(&self.objects)
        );

        self.gray_stack.push(obj_idx);
    }

    fn mark_value(&mut self, value: Value) {
        if let Value::Obj(obj_idx) = value {
            self.mark_object(obj_idx)
        }
    }

    fn mark_array(&mut self, array: &ValueArray) {
        for value in &array.values {
            self.mark_value(*value);
        }
    }

    fn blacken_object(&mut self, obj_idx: ObjIdx) {
        #[cfg(feature = "debug_log_gc")]
        println!(
            "Index {} blacken {}",
            usize::from(obj_idx),
            obj_idx.display_with(&self.objects),
        );

        match &obj_idx.as_obj_slot(&self.objects).obj {
            Obj::BoundMethod(b) => {
                let receiver = b.receiver;
                let method_idx = b.method;
                self.mark_value(receiver);
                self.mark_object(method_idx);
            }
            Obj::Class(c) => {
                let name_idx = c.name;
                let kv_pairs_to_mark = c
                    .methods
                    .entries
                    .iter()
                    .filter_map(|entry| {
                        if let Entry::Occupied { key, value } = entry {
                            Some((key.idx, *value))
                        } else {
                            None
                        }
                    })
                    .collect();
                self.mark_object(name_idx);
                self.mark_table(kv_pairs_to_mark);
            }
            Obj::Closure(c) => {
                let function_idx = c.function;
                let u_indices = c.upvalues.clone(); // TODO: Clone to avoid borrow conflicts
                self.mark_object(function_idx);
                for u_idx in u_indices {
                    self.mark_object(u_idx);
                }
            }
            Obj::Function(f) => {
                let constants = f.chunk.constants.clone(); // TODO: Clone to avoid borrow conflicts
                if let Some(name_idx) = f.name {
                    self.mark_object(name_idx);
                }
                self.mark_array(&constants);
            }
            Obj::Instance(i) => {
                let class_idx = i.class;
                let kv_pairs_to_mark = i
                    .fields
                    .entries
                    .iter()
                    .filter_map(|entry| {
                        if let Entry::Occupied { key, value } = entry {
                            Some((key.idx, *value))
                        } else {
                            None
                        }
                    })
                    .collect();
                self.mark_object(class_idx);
                self.mark_table(kv_pairs_to_mark);
            }
            Obj::Upvalue(u) => {
                if let UpvalueState::Closed(value) = u.state {
                    self.mark_value(value);
                }
            }
            Obj::Native(_) | Obj::String(_) => {}
        }
    }

    fn mark_table(&mut self, kv_pairs_to_mark: Vec<(ObjIdx, Value)>) {
        for (k, v) in kv_pairs_to_mark {
            self.mark_object(k);
            self.mark_value(v);
        }
    }

    fn mark_compiler_roots(&mut self) {
        for i in (0..self.compilers.len()).rev() {
            self.mark_object(self.compilers[i].function);
        }
    }

    fn mark_roots(&mut self) {
        for i in 0..self.stack.len() {
            self.mark_value(self.stack[i]);
        }

        for i in 0..self.frames.len() {
            self.mark_object(self.frames[i].closure);
        }

        for i in 0..self.open_upvalues.len() {
            self.mark_object(self.open_upvalues[i]);
        }

        self.mark_table(
            self.globals
                .entries
                .iter()
                .filter_map(|entry| {
                    if let Entry::Occupied { key, value } = entry {
                        Some((key.idx, *value))
                    } else {
                        None
                    }
                })
                .collect(),
        );
        self.mark_compiler_roots();
        if let Some(init_string) = self.init_string {
            self.mark_object(init_string);
        }
    }

    fn trace_references(&mut self) {
        while let Some(obj_idx) = self.gray_stack.pop() {
            self.blacken_object(obj_idx);
        }
    }

    fn table_remove_white(&mut self) {
        for i in 0..self.strings.entries.len() {
            if let Entry::Occupied { key, .. } = &self.strings.entries[i] {
                let obj_slot = key.idx.as_obj_slot(&self.objects);
                if !obj_slot.is_marked {
                    self.strings.delete(key.idx, key.hash);
                }
            }
        }
    }

    fn sweep(&mut self) {
        for i in 0..self.objects.len() {
            if let Some(obj_slot) = &mut self.objects[i] {
                if obj_slot.is_marked {
                    obj_slot.is_marked = false;
                } else {
                    #[cfg(feature = "debug_log_gc")]
                    println!("Index {} free type {}", i, obj_slot.obj.type_name());

                    self.bytes_allocated -= Self::size_of(obj_slot);
                    self.objects[i] = None;
                    self.free_slots.push(i);
                }
            }
        }
    }

    fn collect_garbage(&mut self) {
        #[cfg(feature = "debug_log_gc")]
        println!("-- gc begin");

        #[cfg(feature = "debug_log_gc")]
        let before = self.bytes_allocated;

        self.mark_roots();
        self.trace_references();
        self.table_remove_white();
        self.sweep();

        self.next_gc = self.bytes_allocated * GC_GROW_FACTOR;

        #[cfg(feature = "debug_log_gc")]
        {
            println!("-- gc end");
            println!(
                "   collected {} bytes (from {} to {}) next at {}",
                before - self.bytes_allocated,
                before,
                self.bytes_allocated,
                self.next_gc
            );
        }
    }

    fn size_of(obj_slot: &ObjSlot) -> usize {
        std::mem::size_of_val(obj_slot) //TODO
    }
}

static START_TIME: OnceLock<Instant> = OnceLock::new();

fn clock_native(_arg_count: usize, _args: &[Value]) -> Value {
    let start = START_TIME.get_or_init(Instant::now);
    Value::Number(start.elapsed().as_secs_f64())
}
