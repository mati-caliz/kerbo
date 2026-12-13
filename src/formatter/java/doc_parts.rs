use super::comments::CommentsHelper;
use super::doc::{BreakOp, Indent, MAX_LINE_WIDTH};
use super::newlines::{line_starts, utf16_len};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Node {
    Level(usize),
    Token(usize),
    Space,
    Break(usize),
    Tok(usize),
}

#[derive(Debug)]
pub struct Level {
    pub plus_indent: Indent,
    pub docs: Vec<Node>,
    pub one_line: bool,
    pub width: Option<usize>,
}

impl Level {
    pub const fn new(plus_indent: Indent) -> Self {
        Self {
            plus_indent,
            docs: Vec::new(),
            one_line: false,
            width: None,
        }
    }
}

#[derive(Debug)]
pub struct BreakDoc {
    pub op: BreakOp,
    pub broken: bool,
    pub new_indent: i32,
}

#[derive(Debug)]
pub struct TokDoc {
    pub tok: usize,
    pub text: String,
}

#[derive(Debug, Clone, Copy)]
pub struct State {
    pub last_indent: i32,
    pub indent: i32,
    pub column: usize,
    pub must_break: bool,
}

impl State {
    pub const fn new(indent: i32, column: usize) -> Self {
        Self {
            last_indent: indent,
            indent,
            column,
            must_break: false,
        }
    }

    pub const fn with_column(self, column: usize) -> Self {
        Self { column, ..self }
    }

    pub const fn with_must_break(self, must_break: bool) -> Self {
        Self { must_break, ..self }
    }

    pub const fn advanced(self, width: usize) -> Self {
        self.with_column(self.column.saturating_add(width))
    }
}

// Con qué se calculan los cortes: el ancho máximo y cómo se reescriben los comentarios.
#[derive(Debug, Clone, Copy)]
pub struct Layout<'helper> {
    pub comments: &'helper CommentsHelper,
    pub max_width: usize,
}

pub fn add_capped(total: usize, width: usize) -> Option<usize> {
    let sum = total.saturating_add(width);
    (sum < MAX_LINE_WIDTH).then_some(sum)
}

pub fn last_line_length(text: &str) -> usize {
    let last_line_start = line_starts(text).last().copied().unwrap_or_default();
    utf16_len(text.get(last_line_start..).unwrap_or_default())
}
