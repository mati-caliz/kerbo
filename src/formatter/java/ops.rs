use std::collections::BTreeMap;

use super::comment_ops::{
    LeadingComments, Placement, imaginary_token_toks, is_forced_break, is_skipped_after_forced_break,
    placement_of, push_unless_space_after_forced_break, trailing_comment_ops,
};
use super::doc::{BreakOp, FillMode, Indent, Op, TokenOp};
use super::input::{JavaInput, Tok, Token};
use super::output::{BlankLineWanted, OutputMarks};

// El recorrido generó un token que no está en el fuente, o se salteó uno: el archivo queda como
// está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mismatch {
    pub position: usize,
}

// Cómo se pegan los comentarios a un token: la sangría de los de antes si cortan, y si los `/* */`
// de después van en la línea siguiente.
#[derive(Debug, Clone)]
pub struct TokenOptions {
    pub plus_indent_comments_before: Indent,
    pub break_and_indent_trailing_comment: Option<Indent>,
}

impl TokenOptions {
    pub const PLAIN: Self = Self {
        plus_indent_comments_before: Indent::ZERO,
        break_and_indent_trailing_comment: None,
    };
}

// `OpsBuilder` de gjf: el recorrido del árbol le pide tokens, espacios, cortes y niveles, y él los
// alinea con los tokens del fuente y les suma los comentarios.
#[derive(Debug)]
pub struct OpsBuilder<'input> {
    pub input: &'input JavaInput,
    pub ops: Vec<Op>,
    pub marks: OutputMarks,
    pub token_index: usize,
    pub input_position: Option<usize>,
    pub depth: usize,
    pub last_partial_format_boundary: Option<usize>,
}

fn first_numbered(input: &JavaInput, token: &Token) -> Option<usize> {
    token
        .before
        .iter()
        .find_map(|tok| input.tok(*tok).index)
        .or_else(|| input.tok(token.tok).index)
}

impl<'input> OpsBuilder<'input> {
    pub fn new(input: &'input JavaInput) -> Self {
        Self {
            input,
            ops: Vec::new(),
            marks: OutputMarks::default(),
            token_index: 0,
            input_position: None,
            depth: 0,
            last_partial_format_boundary: None,
        }
    }

    fn add(&mut self, op: Op) {
        match op {
            Op::Open(_) => self.depth = self.depth.saturating_add(1),
            Op::Close => self.depth = self.depth.saturating_sub(1),
            Op::Token(_) | Op::Space | Op::Break(_) | Op::Tok(_) => {}
        }
        self.ops.push(op);
    }

    pub fn mismatch(&self) -> Mismatch {
        Mismatch {
            position: self.input_position.unwrap_or_default(),
        }
    }

    fn current_tok(&self) -> Option<&'input Tok> {
        let input = self.input;
        input
            .tokens
            .get(self.token_index)
            .map(|token| input.tok(token.tok))
    }

    // `sync`: el recorrido llegó a esta posición del fuente; si quedó atrás un token sin generar,
    // el recorrido está mal.
    pub fn sync(&mut self, position: usize) -> Result<(), Mismatch> {
        if self.input_position.is_some_and(|current| position <= current) {
            return Ok(());
        }
        self.input_position = Some(position);
        if self.current_tok().is_some_and(|tok| position > tok.position) {
            return Err(Mismatch { position });
        }
        Ok(())
    }

    pub fn drain(&mut self) -> Result<(), Mismatch> {
        let position = self.input.text.len().saturating_add(1);
        if self.input_position.is_none_or(|current| position > current) {
            while self.current_tok().is_some_and(|tok| position > tok.position) {
                self.add(Op::Token(TokenOp {
                    token: self.token_index,
                    is_real: false,
                    plus_indent_comments_before: Indent::ZERO,
                    break_and_indent_trailing_comment: None,
                }));
                self.token_index = self.token_index.saturating_add(1);
            }
        }
        self.input_position = Some(position);
        if self.depth == 0 {
            Ok(())
        } else {
            Err(self.mismatch())
        }
    }

    pub fn open(&mut self, plus_indent: Indent) {
        self.add(Op::Open(plus_indent));
    }

    pub fn close(&mut self) {
        self.add(Op::Close);
    }

    pub fn peek_token(&self, skip: usize) -> Option<&'input str> {
        let input = self.input;
        let token = input.tokens.get(self.token_index.saturating_add(skip))?;
        Some(input.tok(token.tok).text.as_str())
    }

    pub fn current_position(&self) -> Option<usize> {
        self.current_tok().map(|tok| tok.position)
    }

    fn emit_token(&mut self, text: &str, is_real: bool, options: TokenOptions) -> Result<(), Mismatch> {
        if self.peek_token(0) == Some(text) {
            self.add(Op::Token(TokenOp {
                token: self.token_index,
                is_real: true,
                plus_indent_comments_before: options.plus_indent_comments_before,
                break_and_indent_trailing_comment: options.break_and_indent_trailing_comment,
            }));
            self.token_index = self.token_index.saturating_add(1);
            Ok(())
        } else if is_real {
            Err(self.mismatch())
        } else {
            Ok(())
        }
    }

    pub fn token_with(&mut self, text: &str, options: TokenOptions) -> Result<(), Mismatch> {
        self.emit_token(text, true, options)
    }

    pub fn token(&mut self, text: &str) -> Result<(), Mismatch> {
        self.emit_token(text, true, TokenOptions::PLAIN)
    }

    pub fn guess_token(&mut self, text: &str) -> Result<(), Mismatch> {
        self.emit_token(text, false, TokenOptions::PLAIN)
    }

    pub fn op(&mut self, text: &str) -> Result<(), Mismatch> {
        for (offset, character) in text.char_indices() {
            let end = offset.saturating_add(character.len_utf8());
            self.token(text.get(offset..end).unwrap_or_default())?;
        }
        Ok(())
    }

    pub fn space(&mut self) {
        self.add(Op::Space);
    }

    pub fn add_break(&mut self, break_op: BreakOp) {
        self.add(Op::Break(break_op));
    }

    pub fn break_op(&mut self, flat: &'static str, plus_indent: Indent) {
        self.add_break(BreakOp {
            fill_mode: FillMode::Unified,
            flat,
            plus_indent,
            tag: None,
        });
    }

    pub fn break_to_fill(&mut self, flat: &'static str) {
        self.add_break(BreakOp::filled(FillMode::Independent, flat));
    }

    pub fn forced_break(&mut self) {
        self.add_break(BreakOp::forced());
    }

    pub fn mark_for_partial_format(&mut self) {
        let Some(last) = self.last_partial_format_boundary else {
            self.last_partial_format_boundary = Some(self.token_index);
            return;
        };
        if self.token_index == last {
            return;
        }
        let input = self.input;
        let low = input
            .tokens
            .get(last)
            .and_then(|start| input.tok(input.start_tok(start)).index);
        let high = input
            .tokens
            .get(self.token_index.saturating_sub(1))
            .and_then(|end| input.tok(input.end_tok(end)).index);
        if let (Some(low), Some(high)) = (low, high) {
            self.marks.mark_for_partial_format(low, high);
        }
        self.last_partial_format_boundary = Some(self.token_index);
    }

    pub fn blank_line_wanted(&mut self, wanted: BlankLineWanted) {
        let input = self.input;
        if let Some(index) = input
            .tokens
            .get(self.token_index)
            .and_then(|token| first_numbered(input, token))
        {
            self.marks.blank_line(index, wanted);
        }
    }

    // `OpsBuilder.build`: los comentarios y saltos de antes y después de cada token se insertan
    // alrededor de él, por fuera de los niveles que lo abren o cierran.
    pub fn build(mut self) -> (Vec<Op>, OutputMarks) {
        self.mark_for_partial_format();
        let mut inserted: BTreeMap<usize, Vec<Op>> = BTreeMap::new();
        let ops = std::mem::take(&mut self.ops);
        for (position, op) in ops.iter().enumerate() {
            let Op::Token(token_op) = op else {
                continue;
            };
            let placement = placement_of(&ops, position);
            let Some(token) = self.input.tokens.get(token_op.token) else {
                continue;
            };
            if token_op.is_real {
                self.real_token_comments(&mut inserted, token_op, placement);
            } else {
                imaginary_token_toks(self.input, token, &mut inserted, placement);
            }
        }
        let count = ops.len();
        let mut new_ops = Vec::with_capacity(count);
        let mut after_forced_break = false;
        for (position, op) in ops.into_iter().enumerate() {
            for each in inserted.remove(&position).unwrap_or_default() {
                push_unless_space_after_forced_break(&mut new_ops, each, &mut after_forced_break);
            }
            if after_forced_break && is_skipped_after_forced_break(&op) {
                continue;
            }
            if !matches!(op, Op::Open(_)) {
                after_forced_break = is_forced_break(&op);
            }
            new_ops.push(op);
        }
        for each in inserted.remove(&count).unwrap_or_default() {
            push_unless_space_after_forced_break(&mut new_ops, each, &mut after_forced_break);
        }
        (new_ops, self.marks)
    }

    fn real_token_comments(
        &mut self,
        inserted: &mut BTreeMap<usize, Vec<Op>>,
        token_op: &TokenOp,
        placement: Placement,
    ) {
        let input = self.input;
        let Some(token) = input.tokens.get(token_op.token) else {
            return;
        };
        let mut leading = LeadingComments::default();
        let mut allow_blank_after_last_comment = false;
        for tok_index in &token.before {
            let tok = input.tok(*tok_index);
            if tok.is_newline() {
                leading.newlines = leading.newlines.saturating_add(1);
            } else if tok.is_comment() {
                allow_blank_after_last_comment =
                    leading.add_comment(tok, *tok_index, &token_op.plus_indent_comments_before);
            }
        }
        if allow_blank_after_last_comment
            && leading.newlines > 1
            && let Some(index) = input.tok(token.tok).index
        {
            self.marks.blank_line(index, BlankLineWanted::Yes);
        }
        if leading.last_was_comment && leading.newlines > 0 {
            leading.ops.push(Op::Break(BreakOp::forced()));
        } else if leading.space {
            leading.ops.push(Op::Space);
        }
        inserted.entry(placement.before).or_default().extend(leading.ops);
        for tok_index in &token.after {
            if input.tok(*tok_index).is_comment() {
                let ops = trailing_comment_ops(input, token_op, *tok_index);
                inserted.entry(placement.after).or_default().extend(ops);
            }
        }
    }
}
