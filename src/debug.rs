use crate::chunk::{Chunk, OpCode};
use crate::compiler::Parser;
use crate::object::ObjSlot;
use crate::vm::VM;

pub(crate) fn disassemble_chunk(chunk: &Chunk, name: &str, objects: &[Option<ObjSlot>]) {
    println!("== {name} ==");

    let mut offset = 0;
    while offset < chunk.code.len() {
        offset = disassemble_instruction(chunk, offset, objects);
    }
}

fn constant_instruction(
    name: &str,
    chunk: &Chunk,
    offset: usize,
    objects: &[Option<ObjSlot>],
) -> usize {
    let constant = chunk.code[offset + 1] as usize;
    println!(
        "{:<16} {:4} '{}'",
        name,
        constant,
        chunk.constants.values[constant].display_with(objects)
    );
    offset + 2
}

fn invoke_instruction(
    name: &str,
    chunk: &Chunk,
    offset: usize,
    objects: &[Option<ObjSlot>],
) -> usize {
    let constant = chunk.code[offset + 1] as usize;
    let arg_count = chunk.code[offset + 2];
    println!(
        "{:<16} ({} args) {:4} '{}'",
        name,
        arg_count,
        constant,
        chunk.constants.values[constant].display_with(objects)
    );
    offset + 3
}

fn simple_instruction(name: &str, offset: usize) -> usize {
    println!("{name}");
    offset + 1
}

fn byte_instruction(name: &str, chunk: &Chunk, offset: usize) -> usize {
    let slot = chunk.code[offset + 1];
    println!("{:<16} {:4}", name, slot);
    offset + 2
}

fn jump_instruction(name: &str, sign: i16, chunk: &Chunk, offset: usize) -> usize {
    let jump = u16::from_be_bytes([chunk.code[offset + 1], chunk.code[offset + 2]]);
    let target = if sign == 1 {
        offset + 3 + jump as usize
    } else {
        offset + 3 - jump as usize
    };
    println!("{:<16} {:4} -> {}", name, offset, target);

    offset + 3
}

fn disassemble_instruction(chunk: &Chunk, mut offset: usize, objects: &[Option<ObjSlot>]) -> usize {
    print!("{offset:04} ");
    if offset > 0 && chunk.lines[offset] == chunk.lines[offset - 1] {
        print!("   | ");
    } else {
        print!("{:4} ", chunk.lines[offset])
    }

    let instruction = chunk.code[offset];
    match OpCode::try_from(instruction) {
        Ok(OpCode::Constant) => constant_instruction("OP_CONSTANT", chunk, offset, objects),
        Ok(OpCode::Nil) => simple_instruction("OP_NIL", offset),
        Ok(OpCode::True) => simple_instruction("OP_TRUE", offset),
        Ok(OpCode::False) => simple_instruction("OP_FALSE", offset),
        Ok(OpCode::Pop) => simple_instruction("OP_POP", offset),
        Ok(OpCode::GetLocal) => byte_instruction("OP_GET_LOCAL", chunk, offset),
        Ok(OpCode::SetLocal) => byte_instruction("OP_SET_LOCAL", chunk, offset),
        Ok(OpCode::GetGlobal) => constant_instruction("OP_GET_GLOBAL", chunk, offset, objects),
        Ok(OpCode::DefineGlobal) => {
            constant_instruction("OP_DEFINE_GLOBAL", chunk, offset, objects)
        }
        Ok(OpCode::SetGlobal) => constant_instruction("OP_SET_GLOBAL", chunk, offset, objects),
        Ok(OpCode::GetUpvalue) => byte_instruction("OP_GET_UPVALUE", chunk, offset),
        Ok(OpCode::SetUpvalue) => byte_instruction("OP_SET_UPVALUE", chunk, offset),
        Ok(OpCode::GetProperty) => constant_instruction("OP_GET_PROPERTY", chunk, offset, objects),
        Ok(OpCode::SetProperty) => constant_instruction("OP_SET_PROPERTY", chunk, offset, objects),
        Ok(OpCode::GetSuper) => constant_instruction("OP_GET_SUPER", chunk, offset, objects),
        Ok(OpCode::Equal) => simple_instruction("OP_EQUAL", offset),
        Ok(OpCode::Greater) => simple_instruction("OP_GREATER", offset),
        Ok(OpCode::Less) => simple_instruction("OP_LESS", offset),
        Ok(OpCode::Add) => simple_instruction("OP_ADD", offset),
        Ok(OpCode::Subtract) => simple_instruction("OP_SUBTRACT", offset),
        Ok(OpCode::Multiply) => simple_instruction("OP_MULTIPLY", offset),
        Ok(OpCode::Divide) => simple_instruction("OP_DIVIDE", offset),
        Ok(OpCode::Not) => simple_instruction("OP_NOT", offset),
        Ok(OpCode::Negate) => simple_instruction("OP_NEGATE", offset),
        Ok(OpCode::Print) => simple_instruction("OP_PRINT", offset),
        Ok(OpCode::Jump) => jump_instruction("OP_JUMP", 1, chunk, offset),
        Ok(OpCode::JumpIfFalse) => jump_instruction("OP_JUMP_IF_FALSE", 1, chunk, offset),
        Ok(OpCode::Loop) => jump_instruction("OP_LOOP", -1, chunk, offset),
        Ok(OpCode::Call) => byte_instruction("OP_CALL", chunk, offset),
        Ok(OpCode::Invoke) => invoke_instruction("OP_INVOKE", chunk, offset, objects),
        Ok(OpCode::SuperInvoke) => invoke_instruction("OP_SUPER_INVOKE", chunk, offset, objects),
        Ok(OpCode::Closure) => {
            offset += 1;
            let constant = chunk.code[offset] as usize;
            offset += 1;
            println!(
                "{:<16} {:4} {}",
                "OP_CLOSURE",
                constant,
                chunk.constants.values[constant].display_with(objects)
            );

            let function = chunk.constants.values[constant]
                .as_obj_idx()
                .as_function(objects);
            for _ in 0..function.upvalue_count {
                let is_local = chunk.code[offset];
                offset += 1;
                let index = chunk.code[offset];
                offset += 1;
                println!(
                    "{:04}      |                     {} {}",
                    offset - 2,
                    if is_local == 1 { "local" } else { "upvalue" },
                    index,
                );
            }

            return offset;
        }
        Ok(OpCode::CloseUpvalue) => simple_instruction("OP_CLOSE_UPVALUE", offset),
        Ok(OpCode::Return) => simple_instruction("OP_RETURN", offset),
        Ok(OpCode::Class) => constant_instruction("OP_CLASS", chunk, offset, objects),
        Ok(OpCode::Inherit) => simple_instruction("OP_INHERIT", offset),
        Ok(OpCode::Method) => constant_instruction("OP_METHOD", chunk, offset, objects),
        Err(_) => {
            println!("Unknown opcode {instruction}");
            offset + 1
        }
    }
}

#[cfg(feature = "debug_trace_execution")]
pub(crate) fn trace_execution(vm: &mut VM) {
    print!("          ");
    for slot in &vm.stack {
        print!("[ {} ]", slot.display_with(&vm.objects));
    }
    println!();
    let frame = vm.frame();
    disassemble_instruction(
        &frame
            .closure
            .as_closure(&vm.objects)
            .function
            .as_function(&vm.objects)
            .chunk,
        frame.ip,
        &vm.objects,
    );
}

#[cfg(not(feature = "debug_trace_execution"))]
#[inline(always)]
pub(crate) fn trace_execution(_vm: &VM) {}

#[cfg(feature = "debug_print_code")]
pub(crate) fn print_code(parser: &Parser) {
    let function = parser
        .current_compiler()
        .function
        .as_function(&parser.vm.objects);
    if !parser.had_error {
        disassemble_chunk(
            &function.chunk,
            function
                .name
                .map_or("<script>", |s| s.as_cstring(&parser.vm.objects)),
            &parser.vm.objects,
        );
    }
}

#[cfg(not(feature = "debug_print_code"))]
#[inline(always)]
pub(crate) fn print_code(_parser: &Parser) {}
