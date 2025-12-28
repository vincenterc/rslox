use crate::{
    chunk::Chunk,
    scanner::{Scanner, Token, TokenType},
};

pub(crate) struct Parser<'a> {
    scanner: Scanner<'a>,
    current: Token<'a>,
    previous: Token<'a>,
    had_error: bool,
    panic_mode: bool,
}

impl<'a> Parser<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            scanner: Scanner::new(source),
            current: Token::default(),
            previous: Token::default(),
            had_error: false,
            panic_mode: false,
        }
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
            TokenType::Error => {}
            _ => eprint!(" at {}", token.lexeme),
        }

        eprintln!(": {}", message);
        self.had_error = true;
    }

    fn advance(&mut self) {
        self.previous = self.current;

        loop {
            self.current = self.scanner.scan_token();
            if self.current.token_type != TokenType::Error {
                break;
            }

            self.error_at(true, self.current.lexeme);
        }
    }

    fn consume(&mut self, token_type: TokenType, message: &str) {
        if self.current.token_type == token_type {
            self.advance();
            return;
        }

        self.error_at(true, message);
    }

    pub(crate) fn compile(&mut self, chunk: &Chunk) -> bool {
        self.advance();
        // self.expression();
        self.consume(TokenType::Eof, "Expect end of expression.");
        !self.had_error
    }
}
