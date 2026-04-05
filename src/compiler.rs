use crate::{
    chunk::{Chunk, OpCode},
    debug::print_code,
    object::{Obj, ObjFunction, ObjIdx},
    scanner::{Lexeme, Scanner, Token, TokenType},
    value::Value,
    vm::VM,
};

pub(crate) const UINT8_COUNT: usize = (u8::MAX as usize) + 1;

#[repr(u8)]
#[derive(Debug, PartialEq, PartialOrd)]
enum Precedence {
    None,
    Assignment, // =
    Or,         // or
    And,        // and
    Equality,   // == !=
    Comparison, // < > <= >=
    Term,       // + -
    Factor,     // * /
    Unary,      // ! -
    Call,       // . ()
    Primary,
}

impl Precedence {
    fn next(self) -> Self {
        let next = (self as u8 + 1).min(Self::Primary as u8);
        unsafe { std::mem::transmute(next) }
    }
}

type ParseFn<'a> = fn(&mut Parser<'a>, bool);

struct ParseRule<'a> {
    prefix: Option<ParseFn<'a>>,
    infix: Option<ParseFn<'a>>,
    precedence: Precedence,
}

struct Local {
    name: Token,
    depth: i32,
    is_captured: bool,
}

struct Upvalue {
    index: u8,
    is_local: bool,
}

#[derive(PartialEq)]
pub(crate) enum FunctionType {
    Function,
    Initializer,
    Method,
    Script,
}

pub(crate) struct Compiler {
    pub(crate) function: ObjIdx,
    function_type: FunctionType,

    locals: Vec<Local>,
    upvalues: Vec<Upvalue>,
    scope_depth: i32,
}

impl Compiler {
    fn new(function_type: FunctionType, function: ObjIdx) -> Self {
        let local = Local {
            name: Token {
                token_type: TokenType::Fun,
                lexeme: if function_type != FunctionType::Function {
                    Lexeme::Static("this")
                } else {
                    Lexeme::Static("")
                },
                line: 0,
            },
            depth: 0,
            is_captured: false,
        };
        let mut locals = Vec::with_capacity(UINT8_COUNT);
        locals.push(local);

        Self {
            function,
            function_type,
            locals,
            upvalues: Vec::new(),
            scope_depth: 0,
        }
    }
}

struct ClassCompiler {
    has_superclass: bool,
}

impl ClassCompiler {
    fn new() -> Self {
        Self {
            has_superclass: false,
        }
    }
}

pub(crate) struct Parser<'a> {
    current: Token,
    previous: Token,
    pub(crate) had_error: bool,
    panic_mode: bool,

    scanner: Scanner<'a>,
    pub(crate) vm: &'a mut VM,
    classes: Vec<ClassCompiler>,
}

impl<'a> Parser<'a> {
    pub(crate) fn new(source: &'a str, vm: &'a mut VM) -> Self {
        Self {
            current: Token::default(),
            previous: Token::default(),
            had_error: false,
            panic_mode: false,
            scanner: Scanner::new(source),
            vm,
            classes: Vec::new(),
        }
    }

    #[inline]
    pub(crate) fn current_compiler(&self) -> &Compiler {
        self.vm.compilers.last().expect("No compiler.")
    }

    #[inline]
    fn current_compiler_mut(&mut self) -> &mut Compiler {
        self.vm.compilers.last_mut().expect("No compiler.")
    }

    #[inline]
    fn current_class(&self) -> Option<&ClassCompiler> {
        self.classes.last()
    }

    #[inline]
    fn current_class_mut(&mut self) -> Option<&mut ClassCompiler> {
        self.classes.last_mut()
    }

    #[inline]
    fn current_chunk(&self) -> &Chunk {
        &self
            .current_compiler()
            .function
            .as_function(&self.vm.objects)
            .chunk
    }

    #[inline]
    fn current_chunk_mut(&mut self) -> &mut Chunk {
        &mut self
            .current_compiler_mut()
            .function
            .as_function_mut(&mut self.vm.objects)
            .chunk
    }

    fn error_at(&mut self, is_current: bool, message: &str) {
        if self.panic_mode {
            return;
        }
        self.panic_mode = true;

        let token = if is_current {
            &self.current
        } else {
            &self.previous
        };

        eprint!("[line {}] Error", token.line);

        match token.token_type {
            TokenType::Eof => eprint!(" at end"),
            TokenType::Error => {
                // Nothing
            }
            _ => eprint!(" at '{}'", token.lexeme.as_str(self.scanner.source)),
        }

        eprintln!(": {}", message);
        self.had_error = true;
    }

    fn error(&mut self, message: &str) {
        self.error_at(false, message);
    }

    fn error_at_current(&mut self, message: Lexeme) {
        self.error_at(true, message.as_str(self.scanner.source))
    }

    fn advance(&mut self) {
        self.previous = self.current;

        loop {
            self.current = self.scanner.scan_token();
            if self.current.token_type != TokenType::Error {
                break;
            }

            self.error_at_current(self.current.lexeme);
        }
    }

    fn consume(&mut self, token_type: TokenType, message: Lexeme) {
        if self.current.token_type == token_type {
            self.advance();
            return;
        }

        self.error_at_current(message);
    }

    fn check(&self, token_type: TokenType) -> bool {
        self.current.token_type == token_type
    }

    fn match_token(&mut self, token_type: TokenType) -> bool {
        if !self.check(token_type) {
            return false;
        };
        self.advance();
        return true;
    }

    fn emit_byte(&mut self, byte: u8) {
        let line = self.previous.line;
        self.current_chunk_mut().write(byte, line);
    }

    fn emit_bytes(&mut self, byte1: u8, byte2: u8) {
        self.emit_byte(byte1);
        self.emit_byte(byte2);
    }

    fn emit_loop(&mut self, loop_start: usize) {
        self.emit_byte(OpCode::Loop.into());

        let offset = self.current_chunk().code.len() - loop_start + 2;
        if offset > u16::MAX as usize {
            self.error("Loop body too large.");
        }

        let [high, low] = (offset as u16).to_be_bytes();
        self.emit_byte(high);
        self.emit_byte(low);
    }

    fn emit_jump(&mut self, instruction: u8) -> usize {
        self.emit_byte(instruction);
        self.emit_byte(0xff);
        self.emit_byte(0xff);

        return self.current_chunk().code.len() - 2;
    }

    fn emit_return(&mut self) {
        if self.current_compiler().function_type == FunctionType::Initializer {
            self.emit_bytes(OpCode::GetLocal.into(), 0);
        } else {
            self.emit_byte(OpCode::Nil.into());
        }

        self.emit_byte(OpCode::Return.into());
    }

    fn make_constant(&mut self, value: Value) -> u8 {
        let constant = self.current_chunk_mut().add_constant(value);
        if constant > u8::MAX as usize {
            self.error("Too many constants in one chunk.");
            return 0;
        }

        constant as u8
    }

    fn emit_constant(&mut self, value: Value) {
        let constant = self.make_constant(value);
        self.emit_bytes(OpCode::Constant.into(), constant);
    }

    fn patch_jump(&mut self, offset: usize) {
        // -2 to adjust for the bytecode for the jump offset itself.
        // self.current_chunk().code.len() - (offset + 2)
        let jump = self.current_chunk().code.len() - offset - 2;

        if jump > u16::MAX as usize {
            self.error("Too much code to jump over.");
        }

        // self.current_chunk().code[offset] = ((jump >> 8) & 0xff) as u8;
        // self.current_chunk().code[offset + 1] = (jump & 0xff) as u8;
        let [high, low] = (jump as u16).to_be_bytes();
        self.current_chunk_mut().code[offset] = high;
        self.current_chunk_mut().code[offset + 1] = low;
    }

    fn init_compiler(&mut self, function_type: FunctionType) {
        let function_name = if function_type != FunctionType::Script {
            Some(
                self.vm
                    .copy_string(self.previous.lexeme.as_str(self.scanner.source)),
            )
        } else {
            None
        };
        if let Some(obj_idx) = function_name {
            self.vm.push(Value::Obj(obj_idx));
        }
        let function_idx = self
            .vm
            .allocate_obj(Obj::Function(ObjFunction::new(function_name)));
        if function_name.is_some() {
            self.vm.pop();
        }
        self.vm
            .compilers
            .push(Compiler::new(function_type, function_idx));
    }

    fn end_compiler(&mut self) -> (ObjIdx, Vec<Upvalue>) {
        self.emit_return();

        print_code(&self);

        let compiler = self.vm.compilers.pop().expect("No compiler to pop.");
        let upvalue = compiler.upvalues;
        let function = compiler.function;
        return (function, upvalue);
    }

    fn begin_scope(&mut self) {
        self.current_compiler_mut().scope_depth += 1;
    }

    fn end_scope(&mut self) {
        self.current_compiler_mut().scope_depth -= 1;

        while self.current_compiler().locals.len() > 0
            && self.current_compiler().locals.last().unwrap().depth
                > self.current_compiler().scope_depth
        {
            if self.current_compiler().locals.last().unwrap().is_captured {
                self.emit_byte(OpCode::CloseUpvalue.into());
            } else {
                self.emit_byte(OpCode::Pop.into());
            }
            self.current_compiler_mut().locals.pop();
        }
    }

    fn identifier_constant(&mut self, name: Lexeme) -> u8 {
        let string_idx = self.vm.copy_string(name.as_str(self.scanner.source));
        self.make_constant(Value::Obj(string_idx))
    }

    fn identifiers_equal(a: &str, b: &str) -> bool {
        a == b
    }

    fn resolve_local(&mut self, compiler_idx: usize, name: &str) -> Option<usize> {
        let compiler = &self.vm.compilers[compiler_idx];

        for (i, local) in compiler.locals.iter().enumerate().rev() {
            if Self::identifiers_equal(name, local.name.lexeme.as_str(self.scanner.source)) {
                if local.depth == -1 {
                    self.error("Can't read local variable in its own initializer.");
                }
                return Some(i);
            }
        }

        None
    }

    fn add_upvalue(&mut self, compiler_idx: usize, index: u8, is_local: bool) -> usize {
        let compiler = &mut self.vm.compilers[compiler_idx];

        for (i, upvalue) in compiler.upvalues.iter().enumerate() {
            if upvalue.index == index && upvalue.is_local == is_local {
                return i;
            }
        }

        let count = compiler.upvalues.len();
        if count == UINT8_COUNT {
            self.error("Too many closure variables in function.");
            return 0;
        }

        compiler.upvalues.push(Upvalue { index, is_local });
        compiler
            .function
            .as_function_mut(&mut self.vm.objects)
            .upvalue_count = count + 1;
        return count;
    }

    fn resolve_upvalue(&mut self, compiler_idx: usize, name: &str) -> Option<usize> {
        if compiler_idx == 0 {
            return None;
        }

        let enclosing_compiler_idx = compiler_idx - 1;

        if let Some(local) = self.resolve_local(enclosing_compiler_idx, name) {
            self.vm.compilers[enclosing_compiler_idx].locals[local].is_captured = true;
            return Some(self.add_upvalue(compiler_idx, local as u8, true));
        }

        if let Some(upvalue) = self.resolve_upvalue(enclosing_compiler_idx, name) {
            return Some(self.add_upvalue(compiler_idx, upvalue as u8, false));
        }

        None
    }

    fn add_local(&mut self, name: Token) {
        if self.current_compiler().locals.len() == UINT8_COUNT {
            self.error("Too many local variables in function.");
            return;
        }

        self.current_compiler_mut().locals.push(Local {
            name,
            depth: -1,
            is_captured: false,
        });
    }

    fn declare_variable(&mut self) {
        if self.current_compiler().scope_depth == 0 {
            return;
        }

        let name = self.previous;
        let mut has_existed = false;
        for local in self.current_compiler().locals.iter().rev() {
            if local.depth != -1 && local.depth < self.current_compiler().scope_depth {
                break;
            }

            if Self::identifiers_equal(
                name.lexeme.as_str(self.scanner.source),
                local.name.lexeme.as_str(self.scanner.source),
            ) {
                has_existed = true;
            }
        }
        if has_existed {
            self.error("Already a variable with this name in this scope.");
        }

        self.add_local(name);
    }

    fn parse_variable(&mut self, error_message: Lexeme) -> u8 {
        self.consume(TokenType::Identifier, error_message);

        self.declare_variable();
        if self.current_compiler().scope_depth > 0 {
            return 0;
        }

        self.identifier_constant(self.previous.lexeme)
    }

    fn mark_initialized(&mut self) {
        if self.current_compiler().scope_depth == 0 {
            return;
        }
        let index = self.current_compiler().locals.len() - 1;
        self.current_compiler_mut().locals[index].depth = self.current_compiler().scope_depth;
    }

    fn define_variable(&mut self, global: u8) {
        if self.current_compiler().scope_depth > 0 {
            self.mark_initialized();
            return;
        }

        self.emit_bytes(OpCode::DefineGlobal.into(), global);
    }

    fn argument_list(&mut self) -> u8 {
        let mut arg_count: u8 = 0;
        if !self.check(TokenType::RightParen) {
            loop {
                self.expression();
                if arg_count == 255 {
                    self.error("Can't have more than 255 arguments.");
                }
                arg_count += 1;

                if !self.match_token(TokenType::Comma) {
                    break;
                }
            }
        }
        self.consume(
            TokenType::RightParen,
            Lexeme::Static("Expect ')' after arguments."),
        );
        arg_count
    }

    fn and_(&mut self, _can_assign: bool) {
        let end_jump = self.emit_jump(OpCode::JumpIfFalse.into());

        self.emit_byte(OpCode::Pop.into());
        self.parse_precedence(Precedence::And);

        self.patch_jump(end_jump);
    }

    fn binary(&mut self, _can_assign: bool) {
        let operator_type = self.previous.token_type;
        let rule = Self::get_rule(operator_type);
        self.parse_precedence(rule.precedence.next());

        match operator_type {
            TokenType::BangEqual => self.emit_bytes(OpCode::Equal.into(), OpCode::Not.into()),
            TokenType::EqualEqual => self.emit_byte(OpCode::Equal.into()),
            TokenType::Greater => self.emit_byte(OpCode::Greater.into()),
            TokenType::GreaterEqual => self.emit_bytes(OpCode::Less.into(), OpCode::Not.into()),
            TokenType::Less => self.emit_byte(OpCode::Less.into()),
            TokenType::LessEqual => self.emit_bytes(OpCode::Greater.into(), OpCode::Not.into()),
            TokenType::Plus => self.emit_byte(OpCode::Add.into()),
            TokenType::Minus => self.emit_byte(OpCode::Subtract.into()),
            TokenType::Star => self.emit_byte(OpCode::Multiply.into()),
            TokenType::Slash => self.emit_byte(OpCode::Divide.into()),
            _ => return, // Unreachable.
        }
    }

    fn call(&mut self, _can_assign: bool) {
        let arg_count = self.argument_list();
        self.emit_bytes(OpCode::Call.into(), arg_count);
    }

    fn dot(&mut self, can_assign: bool) {
        self.consume(
            TokenType::Identifier,
            Lexeme::Static("Expect property name after '.'."),
        );
        let name = self.identifier_constant(self.previous.lexeme);

        if can_assign && self.match_token(TokenType::Equal) {
            self.expression();
            self.emit_bytes(OpCode::SetProperty.into(), name);
        } else if self.match_token(TokenType::LeftParen) {
            let arg_count = self.argument_list();
            self.emit_bytes(OpCode::Invoke.into(), name);
            self.emit_byte(arg_count);
        } else {
            self.emit_bytes(OpCode::GetProperty.into(), name);
        }
    }

    fn literal(&mut self, _can_assign: bool) {
        match self.previous.token_type {
            TokenType::False => self.emit_byte(OpCode::False.into()),
            TokenType::Nil => self.emit_byte(OpCode::Nil.into()),
            TokenType::True => self.emit_byte(OpCode::True.into()),
            _ => return, // // Unreachable.
        }
    }

    fn grouping(&mut self, _can_assign: bool) {
        self.expression();
        self.consume(
            TokenType::RightParen,
            Lexeme::Static("Expect ')' after expression."),
        );
    }

    fn number(&mut self, _can_assign: bool) {
        let value: f64 = self
            .previous
            .lexeme
            .as_str(self.scanner.source)
            .parse()
            .unwrap();
        self.emit_constant(Value::Number(value));
    }

    fn or_(&mut self, _can_assign: bool) {
        let else_jump = self.emit_jump(OpCode::JumpIfFalse.into());
        let end_jump = self.emit_jump(OpCode::Jump.into());

        self.patch_jump(else_jump);
        self.emit_byte(OpCode::Pop.into());

        self.parse_precedence(Precedence::Or);
        self.patch_jump(end_jump);
    }

    fn string(&mut self, _can_assign: bool) {
        let content = &self.previous.lexeme.as_str(self.scanner.source)
            [1..self.previous.lexeme.as_str(self.scanner.source).len() - 1];
        let string_idx = self.vm.copy_string(content);
        self.emit_constant(Value::Obj(string_idx));
    }

    fn named_variable(&mut self, name: Lexeme, can_assign: bool) {
        let current_compiler_idx = self.vm.compilers.len() - 1;

        let (get_op, set_op, arg) = if let Some(slot) =
            self.resolve_local(current_compiler_idx, name.as_str(self.scanner.source))
        {
            (OpCode::GetLocal.into(), OpCode::SetLocal.into(), slot as u8)
        } else if let Some(slot) =
            self.resolve_upvalue(current_compiler_idx, name.as_str(self.scanner.source))
        {
            (
                OpCode::GetUpvalue.into(),
                OpCode::SetUpvalue.into(),
                slot as u8,
            )
        } else {
            (
                OpCode::GetGlobal.into(),
                OpCode::SetGlobal.into(),
                self.identifier_constant(name),
            )
        };

        if can_assign && self.match_token(TokenType::Equal) {
            self.expression();
            self.emit_bytes(set_op, arg);
        } else {
            self.emit_bytes(get_op, arg);
        }
    }

    fn variable(&mut self, can_assign: bool) {
        self.named_variable(self.previous.lexeme, can_assign);
    }

    fn synthetic_token(text: &'static str) -> Token {
        Token {
            token_type: TokenType::Synthesis,
            lexeme: Lexeme::Static(text),
            line: 0,
        }
    }

    fn super_(&mut self, _can_assign: bool) {
        if self.current_class().is_none() {
            self.error("Can't use 'super' outside of a class.");
        } else if !self.current_class().unwrap().has_superclass {
            self.error("Can't use 'super' in a class with no superclass.");
        }

        self.consume(TokenType::Dot, Lexeme::Static("Expect '.' after 'super'."));
        self.consume(
            TokenType::Identifier,
            Lexeme::Static("Expect superclass method name."),
        );
        let name = self.identifier_constant(self.previous.lexeme);

        self.named_variable(Self::synthetic_token("this").lexeme, false);
        if self.match_token(TokenType::LeftParen) {
            let arg_count = self.argument_list();
            self.named_variable(Self::synthetic_token("super").lexeme, false);
            self.emit_bytes(OpCode::SuperInvoke.into(), name);
            self.emit_byte(arg_count);
        } else {
            self.named_variable(Self::synthetic_token("super").lexeme, false);
            self.emit_bytes(OpCode::GetSuper.into(), name);
        }
    }

    fn this(&mut self, _can_assign: bool) {
        if self.current_class().is_none() {
            self.error("Can't use 'this' outside of a class.");
            return;
        }

        self.variable(false);
    }

    fn unary(&mut self, _can_assign: bool) {
        let operator_type = self.previous.token_type;

        // Compile the operand.
        self.parse_precedence(Precedence::Unary);

        // Emit the operator instruction.
        match operator_type {
            TokenType::Bang => self.emit_byte(OpCode::Not.into()),
            TokenType::Minus => self.emit_byte(OpCode::Negate.into()),
            _ => return, // Unreachable.
        }
    }

    fn parse_precedence(&mut self, precedence: Precedence) {
        self.advance();
        let Some(prefix_rule) = Self::get_rule(self.previous.token_type).prefix else {
            self.error("Expect expression.");
            return;
        };

        let can_assign = precedence <= Precedence::Assignment;
        prefix_rule(self, can_assign);

        while precedence <= Self::get_rule(self.current.token_type).precedence {
            self.advance();
            if let Some(infix_rule) = Self::get_rule(self.previous.token_type).infix {
                infix_rule(self, can_assign);
            }
        }

        if can_assign && self.match_token(TokenType::Equal) {
            self.error("Invalid assignment target.");
        }
    }

    fn get_rule(token_type: TokenType) -> ParseRule<'a> {
        match token_type {
            TokenType::LeftParen => ParseRule {
                prefix: Some(Parser::grouping),
                infix: Some(Parser::call),
                precedence: Precedence::Call,
            },
            TokenType::RightParen => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::LeftBrace => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::RightBrace => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Comma => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Dot => ParseRule {
                prefix: None,
                infix: Some(Parser::dot),
                precedence: Precedence::Call,
            },
            TokenType::Minus => ParseRule {
                prefix: Some(Parser::unary),
                infix: Some(Parser::binary),
                precedence: Precedence::Term,
            },
            TokenType::Plus => ParseRule {
                prefix: None,
                infix: Some(Parser::binary),
                precedence: Precedence::Term,
            },
            TokenType::Semicolon => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Slash => ParseRule {
                prefix: None,
                infix: Some(Parser::binary),
                precedence: Precedence::Factor,
            },
            TokenType::Star => ParseRule {
                prefix: None,
                infix: Some(Parser::binary),
                precedence: Precedence::Factor,
            },
            TokenType::Bang => ParseRule {
                prefix: Some(Parser::unary),
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::BangEqual => ParseRule {
                prefix: None,
                infix: Some(Parser::binary),
                precedence: Precedence::Equality,
            },
            TokenType::Equal => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::EqualEqual => ParseRule {
                prefix: None,
                infix: Some(Parser::binary),
                precedence: Precedence::Equality,
            },
            TokenType::Greater => ParseRule {
                prefix: None,
                infix: Some(Parser::binary),
                precedence: Precedence::Comparison,
            },
            TokenType::GreaterEqual => ParseRule {
                prefix: None,
                infix: Some(Parser::binary),
                precedence: Precedence::Comparison,
            },
            TokenType::Less => ParseRule {
                prefix: None,
                infix: Some(Parser::binary),
                precedence: Precedence::Comparison,
            },
            TokenType::LessEqual => ParseRule {
                prefix: None,
                infix: Some(Parser::binary),
                precedence: Precedence::Comparison,
            },
            TokenType::Identifier => ParseRule {
                prefix: Some(Parser::variable),
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::String => ParseRule {
                prefix: Some(Parser::string),
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Number => ParseRule {
                prefix: Some(Parser::number),
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::And => ParseRule {
                prefix: None,
                infix: Some(Parser::and_),
                precedence: Precedence::And,
            },
            TokenType::Class => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Else => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::False => ParseRule {
                prefix: Some(Parser::literal),
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::For => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Fun => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::If => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Nil => ParseRule {
                prefix: Some(Parser::literal),
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Or => ParseRule {
                prefix: None,
                infix: Some(Parser::or_),
                precedence: Precedence::Or,
            },
            TokenType::Print => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Return => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Super => ParseRule {
                prefix: Some(Parser::super_),
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::This => ParseRule {
                prefix: Some(Parser::this),
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::True => ParseRule {
                prefix: Some(Parser::literal),
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Var => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::While => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Error => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Eof => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
            TokenType::Synthesis => ParseRule {
                prefix: None,
                infix: None,
                precedence: Precedence::None,
            },
        }
    }

    fn expression(&mut self) {
        self.parse_precedence(Precedence::Assignment);
    }

    fn block(&mut self) {
        while !self.check(TokenType::RightBrace) && !self.check(TokenType::Eof) {
            self.declaration();
        }

        self.consume(
            TokenType::RightBrace,
            Lexeme::Static("Expect '}' after block."),
        );
    }

    fn function(&mut self, function_type: FunctionType) {
        self.init_compiler(function_type);
        self.begin_scope();

        self.consume(
            TokenType::LeftParen,
            Lexeme::Static("Expect '(' after function name."),
        );
        if !self.check(TokenType::RightParen) {
            loop {
                self.current_compiler_mut()
                    .function
                    .as_function_mut(&mut self.vm.objects)
                    .arity += 1;
                if self
                    .current_compiler()
                    .function
                    .as_function(&self.vm.objects)
                    .arity
                    > 255
                {
                    self.error_at_current(Lexeme::Static("Can't have more than 255 parameters."));
                }
                let constant = self.parse_variable(Lexeme::Static("Expect parameter name."));
                self.define_variable(constant);

                if !self.match_token(TokenType::Comma) {
                    break;
                }
            }
        }
        self.consume(
            TokenType::RightParen,
            Lexeme::Static("Expect ')' after parameters."),
        );
        self.consume(
            TokenType::LeftBrace,
            Lexeme::Static("Expect '{' before function body."),
        );
        self.block();

        let (function_idx, upvalues) = self.end_compiler();
        let constant = self.make_constant(Value::Obj(function_idx));
        self.emit_bytes(OpCode::Closure.into(), constant);

        for upvalue in upvalues {
            self.emit_byte(u8::from(upvalue.is_local));
            self.emit_byte(upvalue.index);
        }
    }

    fn method(&mut self) {
        self.consume(TokenType::Identifier, Lexeme::Static("Expect method name."));
        let constant = self.identifier_constant(self.previous.lexeme);

        let mut func_type = FunctionType::Method;
        if self.previous.lexeme.as_str(self.scanner.source) == "init" {
            func_type = FunctionType::Initializer;
        }

        self.function(func_type);
        self.emit_bytes(OpCode::Method.into(), constant);
    }

    fn class_declaration(&mut self) {
        self.consume(TokenType::Identifier, Lexeme::Static("Expect class name."));
        let class_name = self.previous.lexeme;
        let name_constant = self.identifier_constant(self.previous.lexeme);
        self.declare_variable();

        self.emit_bytes(OpCode::Class.into(), name_constant);
        self.define_variable(name_constant);

        self.classes.push(ClassCompiler::new());

        if self.match_token(TokenType::Less) {
            self.consume(
                TokenType::Identifier,
                Lexeme::Static("Expect superclass name."),
            );
            self.variable(false);

            if Self::identifiers_equal(
                class_name.as_str(self.scanner.source),
                self.previous.lexeme.as_str(self.scanner.source),
            ) {
                self.error("A class can't inherit from itself.");
            }

            self.begin_scope();
            self.add_local(Self::synthetic_token("super"));
            self.define_variable(0);

            self.named_variable(class_name, false);
            self.emit_byte(OpCode::Inherit.into());
            self.current_class_mut().unwrap().has_superclass = true;
        }

        self.named_variable(class_name, false);
        self.consume(
            TokenType::LeftBrace,
            Lexeme::Static("Expect '{' before class body."),
        );
        while !self.check(TokenType::RightBrace) && !self.check(TokenType::Eof) {
            self.method();
        }
        self.consume(
            TokenType::RightBrace,
            Lexeme::Static("Expect '}' after class body."),
        );
        self.emit_byte(OpCode::Pop.into());

        if self.current_class().unwrap().has_superclass {
            self.end_scope();
        }

        self.classes.pop();
    }

    fn fun_declaration(&mut self) {
        let global = self.parse_variable(Lexeme::Static("Expect function name."));
        self.mark_initialized();
        self.function(FunctionType::Function);
        self.define_variable(global);
    }

    fn var_declaration(&mut self) {
        let global = self.parse_variable(Lexeme::Static("Expect variable name."));

        if self.match_token(TokenType::Equal) {
            self.expression();
        } else {
            self.emit_byte(OpCode::Nil.into());
        }
        self.consume(
            TokenType::Semicolon,
            Lexeme::Static("Expect ';' after expression."),
        );

        self.define_variable(global);
    }

    fn expression_statement(&mut self) {
        self.expression();
        self.consume(
            TokenType::Semicolon,
            Lexeme::Static("Expect ';' after expression."),
        );
        self.emit_byte(OpCode::Pop.into());
    }

    fn for_statement(&mut self) {
        self.begin_scope();
        self.consume(
            TokenType::LeftParen,
            Lexeme::Static("Expect '(' after 'for'."),
        );
        if self.match_token(TokenType::Semicolon) {
            // No initializer.
        } else if self.match_token(TokenType::Var) {
            self.var_declaration();
        } else {
            self.expression_statement();
        }

        let mut loop_start = self.current_chunk().code.len();
        let mut exit_jump = None;
        if !self.match_token(TokenType::Semicolon) {
            self.expression();
            self.consume(
                TokenType::Semicolon,
                Lexeme::Static("Expect ';' after loop condition."),
            );

            exit_jump = Some(self.emit_jump(OpCode::JumpIfFalse.into()));
            self.emit_byte(OpCode::Pop.into());
        }

        if !self.match_token(TokenType::RightParen) {
            let body_jump = self.emit_jump(OpCode::Jump.into());
            let increment_start = self.current_chunk().code.len();
            self.expression();
            self.emit_byte(OpCode::Pop.into());
            self.consume(
                TokenType::RightParen,
                Lexeme::Static("Expect ')' after for clauses."),
            );

            self.emit_loop(loop_start);
            loop_start = increment_start;
            self.patch_jump(body_jump);
        }

        self.statement();
        self.emit_loop(loop_start);

        if let Some(jump) = exit_jump {
            self.patch_jump(jump);
            self.emit_byte(OpCode::Pop.into());
        }

        self.end_scope();
    }

    fn if_statement(&mut self) {
        self.consume(
            TokenType::LeftParen,
            Lexeme::Static("Expect '(' after 'if'."),
        );
        self.expression();
        self.consume(
            TokenType::RightParen,
            Lexeme::Static("Expect ')' after condition."),
        );

        let then_jump = self.emit_jump(OpCode::JumpIfFalse.into());
        self.emit_byte(OpCode::Pop.into());
        self.statement();

        let else_jump = self.emit_jump(OpCode::Jump.into());

        self.patch_jump(then_jump);
        self.emit_byte(OpCode::Pop.into());

        if self.match_token(TokenType::Else) {
            self.statement();
        }
        self.patch_jump(else_jump);
    }

    fn print_statement(&mut self) {
        self.expression();
        self.consume(
            TokenType::Semicolon,
            Lexeme::Static("Expect ';' after value."),
        );
        self.emit_byte(OpCode::Print.into());
    }

    fn return_statement(&mut self) {
        if self.current_compiler().function_type == FunctionType::Script {
            self.error("Can't return from top-level code.");
        }

        if self.match_token(TokenType::Semicolon) {
            self.emit_return();
        } else {
            if self.current_compiler().function_type == FunctionType::Initializer {
                self.error("Can't return a value from an initializer.");
            }

            self.expression();
            self.consume(
                TokenType::Semicolon,
                Lexeme::Static("Expect ';' after return value."),
            );
            self.emit_byte(OpCode::Return.into());
        }
    }

    fn while_statement(&mut self) {
        let loop_start = self.current_chunk().code.len();
        self.consume(
            TokenType::LeftParen,
            Lexeme::Static("Expect '(' after 'while'."),
        );
        self.expression();
        self.consume(
            TokenType::RightParen,
            Lexeme::Static("Expect ')' after condition."),
        );

        let exit_jump = self.emit_jump(OpCode::JumpIfFalse.into());
        self.emit_byte(OpCode::Pop.into());
        self.statement();
        self.emit_loop(loop_start);

        self.patch_jump(exit_jump);
        self.emit_byte(OpCode::Pop.into());
    }

    fn synchronize(&mut self) {
        self.panic_mode = false;

        while self.current.token_type != TokenType::Eof {
            if self.previous.token_type == TokenType::Semicolon {
                return;
            }
            match self.current.token_type {
                TokenType::Class
                | TokenType::Fun
                | TokenType::Var
                | TokenType::For
                | TokenType::If
                | TokenType::While
                | TokenType::Print
                | TokenType::Return => return,
                _ => {} //Do nothing
            }

            self.advance();
        }
    }

    fn declaration(&mut self) {
        if self.match_token(TokenType::Class) {
            self.class_declaration();
        } else if self.match_token(TokenType::Fun) {
            self.fun_declaration();
        } else if self.match_token(TokenType::Var) {
            self.var_declaration();
        } else {
            self.statement();
        }

        if self.panic_mode {
            self.synchronize();
        }
    }

    fn statement(&mut self) {
        if self.match_token(TokenType::Print) {
            self.print_statement();
        } else if self.match_token(TokenType::For) {
            self.for_statement();
        } else if self.match_token(TokenType::If) {
            self.if_statement();
        } else if self.match_token(TokenType::Return) {
            self.return_statement();
        } else if self.match_token(TokenType::While) {
            self.while_statement();
        } else if self.match_token(TokenType::LeftBrace) {
            self.begin_scope();
            self.block();
            self.end_scope();
        } else {
            self.expression_statement();
        }
    }

    pub(crate) fn compile(mut self) -> Option<ObjIdx> {
        self.init_compiler(FunctionType::Script);

        self.advance();

        while !self.match_token(TokenType::Eof) {
            self.declaration();
        }

        let had_error = self.had_error;
        let (function_idx, _) = self.end_compiler();
        (!had_error).then_some(function_idx)
    }
}
