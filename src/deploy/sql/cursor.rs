use super::lexer::Token;

const STATEMENT_END: char = ';';
const LIST_SEPARATOR: char = ',';
pub const TABLE_QUALIFIERS: &[&str] = &["global", "local", "temp", "temporary", "unlogged"];
const DESCENDANTS_MARK: char = '*';
const OPEN_PARENTHESIS: char = '(';
const CLOSE_PARENTHESIS: char = ')';
const QUALIFIER_SEPARATOR: char = '.';

pub fn statements(tokens: &[Token]) -> Vec<&[Token]> {
    tokens
        .split(|token| token.is_symbol(STATEMENT_END))
        .filter(|statement| !statement.is_empty())
        .collect()
}

// Los tokens que están fuera de todo paréntesis, con su posición, sin contar los paréntesis.
pub fn top_level_tokens(tokens: &[Token]) -> impl Iterator<Item = (usize, &Token)> {
    let mut depth = 0_usize;
    tokens.iter().enumerate().filter(move |(_, token)| {
        if token.is_symbol(OPEN_PARENTHESIS) {
            depth = depth.saturating_add(1);
            false
        } else if token.is_symbol(CLOSE_PARENTHESIS) {
            depth = depth.saturating_sub(1);
            false
        } else {
            depth == 0
        }
    })
}

// La posición del paréntesis que cierra el que abre al principio de los tokens.
pub fn closing_parenthesis(tokens: &[Token]) -> Option<usize> {
    let mut depth = 0_usize;
    tokens.iter().position(|token| {
        if token.is_symbol(OPEN_PARENTHESIS) {
            depth = depth.saturating_add(1);
        } else if token.is_symbol(CLOSE_PARENTHESIS) {
            depth = depth.saturating_sub(1);
            return depth == 0;
        }
        false
    })
}

pub fn top_level_items(tokens: &[Token]) -> Vec<&[Token]> {
    let mut items = Vec::new();
    let mut start = 0_usize;
    for (index, _) in top_level_tokens(tokens).filter(|(_, token)| token.is_symbol(LIST_SEPARATOR)) {
        items.extend(tokens.get(start..index));
        start = index.saturating_add(1);
    }
    items.extend(tokens.get(start..));
    items.retain(|item| !item.is_empty());
    items
}

pub fn top_level_words(tokens: &[Token]) -> Vec<&str> {
    top_level_tokens(tokens)
        .filter_map(|(_, token)| token.word())
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct Cursor<'tokens> {
    tokens: &'tokens [Token],
}

impl<'tokens> Cursor<'tokens> {
    pub const fn new(tokens: &'tokens [Token]) -> Self {
        Self { tokens }
    }

    pub const fn peek(&self) -> Option<&'tokens Token> {
        self.tokens.first()
    }

    pub const fn rest(&self) -> &'tokens [Token] {
        self.tokens
    }

    pub fn next_token(&mut self) -> Option<&'tokens Token> {
        let (first, rest) = self.tokens.split_first()?;
        self.tokens = rest;
        Some(first)
    }

    pub fn eat(&mut self, word: &str) -> bool {
        let found = self.peek().is_some_and(|token| token.is_word(word));
        if found {
            self.next_token();
        }
        found
    }

    // `CREATE [OR REPLACE] [TEMP | UNLOGGED ...] TABLE [IF NOT EXISTS]`: si no es una creación de tabla,
    // deja el cursor donde haya llegado y devuelve false.
    pub fn eat_create_table(&mut self) -> bool {
        if !self.eat("create") {
            return false;
        }
        self.eat_sequence(&["or", "replace"]);
        while self.eat_any(TABLE_QUALIFIERS) {}
        if !self.eat("table") {
            return false;
        }
        self.eat_sequence(&["if", "not", "exists"]);
        true
    }

    // Lo que sigue, sin el `*` que pide incluir las tablas hijas (`ALTER TABLE ONLY padre *`).
    pub fn rest_after_descendants(&self) -> &'tokens [Token] {
        let rest = self.tokens;
        rest.split_first()
            .filter(|(first, _)| first.is_symbol(DESCENDANTS_MARK))
            .map_or(rest, |(_, after)| after)
    }

    pub fn eat_sequence(&mut self, words: &[&str]) -> bool {
        let matches = words.len() <= self.tokens.len()
            && words
                .iter()
                .zip(self.tokens)
                .all(|(word, token)| token.is_word(word));
        if matches {
            self.tokens = self.tokens.get(words.len()..).unwrap_or_default();
        }
        matches
    }

    pub fn eat_any(&mut self, words: &[&str]) -> bool {
        words.iter().any(|word| self.eat(word))
    }

    pub fn qualified_name(&mut self) -> Vec<&'tokens Token> {
        let mut parts = Vec::new();
        while let Some(part) = self.peek().filter(|token| token.identifier().is_some()) {
            self.next_token();
            parts.push(part);
            if !self
                .peek()
                .is_some_and(|token| token.is_symbol(QUALIFIER_SEPARATOR))
            {
                break;
            }
            self.next_token();
        }
        parts
    }
}

pub fn normalized(parts: &[&Token]) -> Vec<String> {
    parts.iter().filter_map(|part| part.identifier()).collect()
}

pub fn last_raw(parts: &[&Token]) -> Option<String> {
    parts.last().map(|part| part.raw.clone())
}
