use super::doc::MAX_LINE_WIDTH;
use super::newlines::utf16_len;
use std::cell::Cell;
use std::rc::Rc;

// `BreakTag` de gjf: recuerda si un corte se tomó, para decidir sangrías y líneas en blanco.
pub type BreakTag = Rc<Cell<Option<bool>>>;

pub fn new_tag() -> BreakTag {
    Rc::new(Cell::new(None))
}

fn was_break_taken(tag: &BreakTag) -> bool {
    tag.get().unwrap_or(false)
}

#[derive(Debug, Clone)]
pub enum Indent {
    Const(i32),
    If(BreakTag, Rc<Self>, Rc<Self>),
}

impl Indent {
    pub const ZERO: Self = Self::Const(0);

    pub fn eval(&self) -> i32 {
        match self {
            Self::Const(amount) => *amount,
            Self::If(tag, then_indent, else_indent) => {
                if was_break_taken(tag) {
                    then_indent.eval()
                } else {
                    else_indent.eval()
                }
            }
        }
    }

    pub fn conditional(tag: &BreakTag, then_indent: Self, else_indent: Self) -> Self {
        Self::If(Rc::clone(tag), Rc::new(then_indent), Rc::new(else_indent))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillMode {
    Unified,
    Independent,
    Forced,
}

#[derive(Debug, Clone)]
pub struct BreakOp {
    pub fill_mode: FillMode,
    pub flat: &'static str,
    pub plus_indent: Indent,
    pub tag: Option<BreakTag>,
}

impl BreakOp {
    pub const fn forced() -> Self {
        Self {
            fill_mode: FillMode::Forced,
            flat: "",
            plus_indent: Indent::ZERO,
            tag: None,
        }
    }

    pub const fn filled(fill_mode: FillMode, flat: &'static str) -> Self {
        Self {
            fill_mode,
            flat,
            plus_indent: Indent::ZERO,
            tag: None,
        }
    }

    pub fn with_tag(self, tag: Option<BreakTag>) -> Self {
        Self { tag, ..self }
    }

    pub fn is_forced(&self) -> bool {
        self.fill_mode == FillMode::Forced
    }

    pub fn width(&self) -> usize {
        if self.is_forced() {
            MAX_LINE_WIDTH
        } else {
            utf16_len(self.flat)
        }
    }
}

#[derive(Debug, Clone)]
pub struct TokenOp {
    pub token: usize,
    pub is_real: bool,
    pub plus_indent_comments_before: Indent,
    pub break_and_indent_trailing_comment: Option<Indent>,
}

// Lo que arma `OpsBuilder`: abrir y cerrar niveles, tokens, espacios, cortes y comentarios (`Tok`).
#[derive(Debug, Clone)]
pub enum Op {
    Open(Indent),
    Close,
    Token(TokenOp),
    Space,
    Break(BreakOp),
    Tok(usize),
}
