use super::input::LexError;

// Lo que el escáner de javac separa: espacios, comentarios, palabras (identificadores, literales)
// y operadores, que gjf después parte de a un carácter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawKind {
    Whitespace,
    Comment,
    Word,
    Operator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawToken {
    pub kind: RawKind,
    pub start: usize,
    pub end: usize,
}

const TEXT_BLOCK_QUOTES: &str = "\"\"\"";
const MARKDOWN_COMMENT: &str = "///";

const fn is_java_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | 0x0C | b'\n' | b'\r')
}

pub(super) fn is_identifier_start(character: char) -> bool {
    character.is_alphabetic() || character == '_' || character == '$'
}

pub(super) fn is_identifier_part(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

struct Lexer<'source> {
    text: &'source str,
    bytes: &'source [u8],
    position: usize,
}

impl Lexer<'_> {
    fn byte(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.position.saturating_add(offset)).copied()
    }

    fn rest(&self) -> &str {
        self.text.get(self.position..).unwrap_or_default()
    }

    fn advance_while(&mut self, mut accepts: impl FnMut(u8) -> bool) {
        while self.byte(0).is_some_and(&mut accepts) {
            self.position = self.position.saturating_add(1);
        }
    }

    const fn error(&self) -> LexError {
        LexError {
            position: self.position,
        }
    }

    fn line_end(&mut self) {
        self.advance_while(|byte| byte != b'\n' && byte != b'\r');
    }

    // Desde Java 23 las líneas `///` seguidas (con espacios delante) son un solo comentario.
    fn line_comment(&mut self) {
        let is_markdown = self.rest().starts_with(MARKDOWN_COMMENT);
        self.line_end();
        if !is_markdown {
            return;
        }
        loop {
            let terminator = if self.rest().starts_with("\r\n") { 2 } else { 1 };
            let next_line = self.rest().get(terminator..).unwrap_or_default();
            let content = next_line.trim_start_matches([' ', '\t', '\u{000C}']);
            if self.byte(0).is_none() || !content.starts_with(MARKDOWN_COMMENT) {
                return;
            }
            self.position = self
                .position
                .saturating_add(terminator)
                .saturating_add(next_line.len().saturating_sub(content.len()));
            self.line_end();
        }
    }

    fn block_comment(&mut self) -> Result<(), LexError> {
        let Some(end) = self.rest().get(2..).and_then(|rest| rest.find("*/")) else {
            return Err(self.error());
        };
        self.position = self.position.saturating_add(end).saturating_add(4);
        Ok(())
    }

    fn quoted(&mut self, quote: u8) -> Result<(), LexError> {
        self.position = self.position.saturating_add(1);
        loop {
            match self.byte(0) {
                None | Some(b'\n' | b'\r') => return Err(self.error()),
                Some(b'\\') => self.position = self.position.saturating_add(2),
                Some(byte) if byte == quote => {
                    self.position = self.position.saturating_add(1);
                    return Ok(());
                }
                Some(_) => self.position = self.position.saturating_add(1),
            }
        }
    }

    fn text_block(&mut self) -> Result<(), LexError> {
        self.position = self.position.saturating_add(TEXT_BLOCK_QUOTES.len());
        loop {
            match self.byte(0) {
                None => return Err(self.error()),
                Some(b'\\') => self.position = self.position.saturating_add(2),
                Some(b'"') if self.rest().starts_with(TEXT_BLOCK_QUOTES) => {
                    self.position = self.position.saturating_add(TEXT_BLOCK_QUOTES.len());
                    return Ok(());
                }
                Some(_) => self.position = self.position.saturating_add(1),
            }
        }
    }

    fn digits(&mut self, radix_digit: fn(u8) -> bool) {
        self.advance_while(|byte| radix_digit(byte) || byte == b'_');
    }

    fn exponent(&mut self, markers: [u8; 2]) {
        if self.byte(0).is_some_and(|byte| markers.contains(&byte)) {
            self.position = self.position.saturating_add(1);
            if matches!(self.byte(0), Some(b'+' | b'-')) {
                self.position = self.position.saturating_add(1);
            }
            self.digits(|byte| byte.is_ascii_digit());
        }
    }

    fn suffix(&mut self) {
        if matches!(self.byte(0), Some(b'l' | b'L' | b'f' | b'F' | b'd' | b'D')) {
            self.position = self.position.saturating_add(1);
        }
    }

    // Un literal numérico como lo escanea javac: decimal, hexadecimal (con exponente `p`), binario
    // u octal, con guiones bajos, punto, exponente y sufijo.
    fn number(&mut self) {
        let prefix = self.byte(1).map(|byte| byte.to_ascii_lowercase());
        if self.byte(0) == Some(b'0') && prefix == Some(b'x') {
            self.position = self.position.saturating_add(2);
            self.digits(|byte| byte.is_ascii_hexdigit());
            if self.byte(0) == Some(b'.') {
                self.position = self.position.saturating_add(1);
                self.digits(|byte| byte.is_ascii_hexdigit());
            }
            self.exponent(*b"pP");
        } else if self.byte(0) == Some(b'0') && prefix == Some(b'b') {
            self.position = self.position.saturating_add(2);
            self.digits(|byte| byte == b'0' || byte == b'1');
        } else {
            self.digits(|byte| byte.is_ascii_digit());
            if self.byte(0) == Some(b'.') {
                self.position = self.position.saturating_add(1);
                self.digits(|byte| byte.is_ascii_digit());
            }
            self.exponent(*b"eE");
        }
        self.suffix();
    }

    fn identifier(&mut self) {
        let length: usize = self
            .rest()
            .chars()
            .take_while(|character| is_identifier_part(*character))
            .map(char::len_utf8)
            .sum();
        self.position = self.position.saturating_add(length);
    }

    fn next_kind(&mut self) -> Result<RawKind, LexError> {
        let Some(first) = self.rest().chars().next() else {
            return Err(self.error());
        };
        let second = self.byte(1);
        if first.is_ascii() && is_java_whitespace(self.byte(0).unwrap_or_default()) {
            self.advance_while(is_java_whitespace);
            return Ok(RawKind::Whitespace);
        }
        match (first, second) {
            ('/', Some(b'/')) => {
                self.line_comment();
                Ok(RawKind::Comment)
            }
            ('/', Some(b'*')) => self.block_comment().map(|()| RawKind::Comment),
            ('"', _) if self.rest().starts_with(TEXT_BLOCK_QUOTES) => {
                self.text_block().map(|()| RawKind::Word)
            }
            ('"' | '\'', _) => self
                .quoted(self.byte(0).unwrap_or_default())
                .map(|()| RawKind::Word),
            ('.', Some(digit)) if digit.is_ascii_digit() => {
                self.number();
                Ok(RawKind::Word)
            }
            (digit, _) if digit.is_ascii_digit() => {
                self.number();
                Ok(RawKind::Word)
            }
            ('\\', _) => Err(self.error()),
            (character, _) if is_identifier_start(character) => {
                self.identifier();
                Ok(RawKind::Word)
            }
            (character, _) => {
                self.position = self.position.saturating_add(character.len_utf8());
                Ok(RawKind::Operator)
            }
        }
    }
}

pub fn raw_tokens(text: &str) -> Result<Vec<RawToken>, LexError> {
    let mut lexer = Lexer {
        text,
        bytes: text.as_bytes(),
        position: 0,
    };
    let mut tokens = Vec::new();
    while lexer.position < text.len() {
        let start = lexer.position;
        let kind = lexer.next_kind()?;
        tokens.push(RawToken {
            kind,
            start,
            end: lexer.position.min(text.len()),
        });
    }
    Ok(tokens)
}
