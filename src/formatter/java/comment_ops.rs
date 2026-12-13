use super::doc::{BreakOp, FillMode, Indent, Op, TokenOp};
use super::input::{JavaInput, Tok, Token};
use std::collections::BTreeMap;

pub fn make_comment(tok: &Tok, tok_index: usize) -> Vec<Op> {
    if tok.is_slash_star_comment() {
        vec![Op::Tok(tok_index)]
    } else {
        vec![Op::Tok(tok_index), Op::Break(BreakOp::forced())]
    }
}

// Dónde van los comentarios de un token: antes de los niveles que abre y después de los que cierra.
#[derive(Debug, Clone, Copy)]
pub struct Placement {
    pub before: usize,
    pub after: usize,
}

pub fn placement_of(ops: &[Op], position: usize) -> Placement {
    let mut before = position;
    while before > 0 && matches!(ops.get(before.saturating_sub(1)), Some(Op::Open(_))) {
        before = before.saturating_sub(1);
    }
    let mut after = position;
    while matches!(ops.get(after.saturating_add(1)), Some(Op::Close)) {
        after = after.saturating_add(1);
    }
    Placement {
        before,
        after: after.saturating_add(1),
    }
}

pub fn push_unless_space_after_forced_break(new_ops: &mut Vec<Op>, op: Op, after_forced_break: &mut bool) {
    if !(*after_forced_break && matches!(op, Op::Space)) {
        *after_forced_break = is_forced_break(&op);
        new_ops.push(op);
    }
}

pub fn is_skipped_after_forced_break(op: &Op) -> bool {
    matches!(op, Op::Space)
        || matches!(op, Op::Break(break_op) if break_op.plus_indent.eval() == 0 && break_op.flat == " ")
}

// El token es imaginario (`drain`): sus comentarios y espacios se copian tal cual.
pub fn imaginary_token_toks(
    input: &JavaInput,
    token: &Token,
    inserted: &mut BTreeMap<usize, Vec<Op>>,
    placement: Placement,
) {
    let mut newlines = 0_usize;
    let mut last_was_comment = false;
    for tok_index in &token.before {
        let tok = input.tok(*tok_index);
        if tok.is_newline() {
            newlines = newlines.saturating_add(1);
        } else if tok.is_comment() {
            newlines = 0;
            last_was_comment = true;
        }
        let ops = inserted.entry(placement.before).or_default();
        if last_was_comment && newlines > 0 {
            ops.push(Op::Break(BreakOp::forced()));
        }
        ops.push(Op::Tok(*tok_index));
    }
    for tok_index in &token.after {
        inserted
            .entry(placement.after)
            .or_default()
            .push(Op::Tok(*tok_index));
    }
}

pub fn trailing_comment_ops(input: &JavaInput, token_op: &TokenOp, tok_index: usize) -> Vec<Op> {
    let tok = input.tok(tok_index);
    let break_after = tok.is_javadoc_comment()
        || (tok.is_slash_star_comment() && token_op.break_and_indent_trailing_comment.is_some());
    let mut ops = Vec::new();
    if break_after {
        ops.push(Op::Break(BreakOp {
            plus_indent: token_op
                .break_and_indent_trailing_comment
                .clone()
                .unwrap_or(Indent::ZERO),
            ..BreakOp::forced()
        }));
    } else {
        ops.push(Op::Space);
    }
    ops.extend(make_comment(tok, tok_index));
    if break_after {
        ops.push(Op::Break(BreakOp::forced()));
    }
    ops
}

// Lo que se acumula mientras se recorren los comentarios de antes de un token real.
#[derive(Debug, Default)]
pub struct LeadingComments {
    pub ops: Vec<Op>,
    pub newlines: usize,
    pub space: bool,
    pub last_was_comment: bool,
}

impl LeadingComments {
    pub fn add_comment(&mut self, tok: &Tok, tok_index: usize, plus_indent: &Indent) -> bool {
        let fill_mode = if tok.is_slash_slash_comment() {
            FillMode::Forced
        } else {
            FillMode::Unified
        };
        self.ops.push(Op::Break(BreakOp {
            fill_mode,
            flat: "",
            plus_indent: plus_indent.clone(),
            tag: None,
        }));
        self.ops.extend(make_comment(tok, tok_index));
        self.space = tok.is_slash_star_comment();
        self.newlines = 0;
        self.last_was_comment = true;
        if tok.is_javadoc_comment() {
            self.ops.push(Op::Break(BreakOp::forced()));
        }
        tok.is_slash_slash_comment() || (tok.is_slash_star_comment() && !tok.is_javadoc_comment())
    }
}

pub fn is_forced_break(op: &Op) -> bool {
    matches!(op, Op::Break(break_op) if break_op.is_forced())
}
