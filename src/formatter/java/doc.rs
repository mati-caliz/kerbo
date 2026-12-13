use super::comments::reformat_parameter_comment;
pub use super::doc_parts::Layout;
use super::doc_parts::{BreakDoc, Level, Node, State, TokDoc, add_capped, last_line_length};
use super::input::JavaInput;
use super::newlines::{first_break, utf16_len};
pub use super::op::{BreakOp, BreakTag, FillMode, Indent, Op, TokenOp, new_tag};
use super::output::JavaOutput;

pub const MAX_LINE_WIDTH: usize = 1000;
const SLASH_SLASH_WITH_SPACE: &str = "// ";

// El documento de gjf: niveles anidados con sus cortes, sobre los tokens del fuente.
#[derive(Debug)]
pub struct Doc<'input> {
    input: &'input JavaInput,
    levels: Vec<Level>,
    breaks: Vec<BreakDoc>,
    token_ops: Vec<TokenOp>,
    toks: Vec<TokDoc>,
}

const ROOT: usize = 0;

impl<'input> Doc<'input> {
    // `DocBuilder`: los elementos van al nivel donde cayó el último corte, aunque ese nivel ya se
    // haya cerrado; así lo hace gjf.
    pub fn build(input: &'input JavaInput, ops: Vec<Op>) -> Self {
        let mut doc = Self {
            input,
            levels: vec![Level::new(Indent::ZERO)],
            breaks: Vec::new(),
            token_ops: Vec::new(),
            toks: Vec::new(),
        };
        let mut stack = vec![ROOT];
        let mut append_level = ROOT;
        for op in ops {
            let node = match op {
                Op::Open(plus_indent) => {
                    doc.levels.push(Level::new(plus_indent));
                    stack.push(doc.levels.len().saturating_sub(1));
                    continue;
                }
                Op::Close => {
                    doc.close_level(&mut stack);
                    continue;
                }
                Op::Token(token) => {
                    doc.token_ops.push(token);
                    Node::Token(doc.token_ops.len().saturating_sub(1))
                }
                Op::Space => Node::Space,
                Op::Break(op) => {
                    append_level = stack.last().copied().unwrap_or(ROOT);
                    doc.breaks.push(BreakDoc {
                        op,
                        broken: false,
                        new_indent: -1,
                    });
                    Node::Break(doc.breaks.len().saturating_sub(1))
                }
                Op::Tok(tok) => {
                    doc.toks.push(TokDoc {
                        tok,
                        text: String::new(),
                    });
                    Node::Tok(doc.toks.len().saturating_sub(1))
                }
            };
            doc.push_to(append_level, node);
        }
        doc
    }

    fn close_level(&mut self, stack: &mut Vec<usize>) {
        if let Some(top) = stack.pop()
            && let Some(parent) = stack.last().copied()
        {
            self.push_to(parent, Node::Level(top));
        }
    }

    fn push_to(&mut self, level: usize, node: Node) {
        if let Some(level) = self.levels.get_mut(level) {
            level.docs.push(node);
        }
    }

    fn docs(&self, level: usize) -> Vec<Node> {
        self.levels
            .get(level)
            .map(|level| level.docs.clone())
            .unwrap_or_default()
    }

    fn token_op(&self, token: usize) -> Option<&TokenOp> {
        self.token_ops.get(token)
    }

    fn token_text(&self, token: usize) -> &str {
        self.token_op(token)
            .map_or("", |op| self.input.token_tok(op.token).text.as_str())
    }

    fn tok_of(&self, index: usize) -> Option<&super::input::Tok> {
        self.toks.get(index).map(|tok_doc| self.input.tok(tok_doc.tok))
    }

    fn break_op(&self, index: usize) -> Option<&BreakOp> {
        self.breaks.get(index).map(|break_doc| &break_doc.op)
    }

    fn tok_width(&self, index: usize) -> usize {
        let Some(tok) = self.tok_of(index) else {
            return 0;
        };
        let line_break = first_break(&tok.text);
        if !tok.is_comment() {
            return if line_break.is_some() {
                MAX_LINE_WIDTH
            } else {
                tok.length()
            };
        }
        if let Some(first_line_end) = line_break.filter(|offset| *offset > 0) {
            return utf16_len(tok.text.get(..first_line_end).unwrap_or_default());
        }
        if tok.is_slash_slash_comment() && !tok.text.starts_with(SLASH_SLASH_WITH_SPACE) {
            return tok.length().saturating_add(1);
        }
        reformat_parameter_comment(tok).map_or_else(|| tok.length(), |text| utf16_len(&text))
    }

    fn token_width(&self, token: usize) -> usize {
        let text = self.token_text(token);
        if first_break(text).is_some() {
            MAX_LINE_WIDTH
        } else {
            utf16_len(text)
        }
    }

    fn width(&mut self, node: Node) -> usize {
        match node {
            Node::Level(level) => self.level_width(level),
            Node::Token(token) => self.token_width(token),
            Node::Space => 1,
            Node::Break(index) => self.break_op(index).map_or(0, BreakOp::width),
            Node::Tok(index) => self.tok_width(index),
        }
    }

    fn widths(&mut self, nodes: &[Node]) -> usize {
        let mut total = 0;
        for node in nodes {
            let width = self.width(*node);
            match add_capped(total, width) {
                Some(sum) => total = sum,
                None => return MAX_LINE_WIDTH,
            }
        }
        total
    }

    fn level_width(&mut self, level: usize) -> usize {
        if let Some(width) = self.levels.get(level).and_then(|level| level.width) {
            return width;
        }
        let docs = self.docs(level);
        let width = self.widths(&docs);
        if let Some(level) = self.levels.get_mut(level) {
            level.width = Some(width);
        }
        width
    }

    pub fn compute_breaks(&mut self, layout: Layout<'_>) {
        self.level_breaks(layout, ROOT, State::new(0, 0));
    }

    fn node_breaks(&mut self, layout: Layout<'_>, node: Node, state: State) -> State {
        match node {
            Node::Level(level) => self.level_breaks(layout, level, state),
            Node::Token(token) => state.advanced(self.token_width(token)),
            Node::Space => state.advanced(1),
            Node::Break(_) => state,
            Node::Tok(index) => {
                let text = self
                    .tok_of(index)
                    .map(|tok| layout.comments.rewrite(tok, state.column))
                    .unwrap_or_default();
                let advanced = state.advanced(last_line_length(&text));
                if let Some(tok_doc) = self.toks.get_mut(index) {
                    tok_doc.text = text;
                }
                advanced
            }
        }
    }

    fn level_breaks(&mut self, layout: Layout<'_>, level: usize, state: State) -> State {
        let width = self.level_width(level);
        if state.column.saturating_add(width) <= layout.max_width {
            if let Some(level) = self.levels.get_mut(level) {
                level.one_line = true;
            }
            return state.advanced(width);
        }
        let plus_indent = self.levels.get(level).map_or(0, |level| level.plus_indent.eval());
        let indent = state.indent.saturating_add(plus_indent);
        let broken = self.compute_broken(layout, level, State::new(indent, state.column));
        state.with_column(broken.column)
    }

    fn compute_broken(&mut self, layout: Layout<'_>, level: usize, state: State) -> State {
        let mut splits: Vec<(Option<usize>, Vec<Node>)> = vec![(None, Vec::new())];
        for node in self.docs(level) {
            if let Node::Break(index) = node {
                splits.push((Some(index), Vec::new()));
            } else if let Some((_, split)) = splits.last_mut() {
                split.push(node);
            }
        }
        let mut state = state;
        for split in &splits {
            state = self.break_and_split(layout, state, split);
        }
        state
    }

    fn break_and_split(
        &mut self,
        layout: Layout<'_>,
        state: State,
        (break_index, split): &(Option<usize>, Vec<Node>),
    ) -> State {
        let split_width = self.widths(split);
        let mut state = state;
        if let Some(index) = *break_index {
            let break_width = self.break_op(index).map_or(0, BreakOp::width);
            let is_unified = self
                .break_op(index)
                .is_some_and(|op| op.fill_mode == FillMode::Unified);
            let overflows = state
                .column
                .saturating_add(break_width)
                .saturating_add(split_width)
                > layout.max_width;
            state = self.take_break(index, state, is_unified || state.must_break || overflows);
        }
        let enough_room = state.column.saturating_add(split_width) <= layout.max_width;
        state = state.with_must_break(false);
        for node in split {
            state = self.node_breaks(layout, *node, state);
        }
        if enough_room {
            state
        } else {
            state.with_must_break(true)
        }
    }

    fn take_break(&mut self, index: usize, state: State, broken: bool) -> State {
        let Some(break_doc) = self.breaks.get_mut(index) else {
            return state;
        };
        if let Some(tag) = &break_doc.op.tag {
            tag.set(Some(broken));
        }
        break_doc.broken = broken;
        if !broken {
            break_doc.new_indent = -1;
            return state.advanced(utf16_len(break_doc.op.flat));
        }
        let new_indent = state
            .last_indent
            .saturating_add(break_doc.op.plus_indent.eval())
            .max(0);
        break_doc.new_indent = new_indent;
        state.with_column(usize::try_from(new_indent).unwrap_or_default())
    }

    fn flat_tok(&self, index: usize, text: &mut String) {
        let Some(tok) = self.tok_of(index) else {
            return;
        };
        if tok.is_slash_slash_comment() && !tok.text.starts_with(SLASH_SLASH_WITH_SPACE) {
            text.push_str(SLASH_SLASH_WITH_SPACE);
            text.push_str(tok.text.get(2..).unwrap_or_default());
        } else {
            text.push_str(&reformat_parameter_comment(tok).unwrap_or_else(|| tok.text.clone()));
        }
    }

    fn flat(&self, node: Node, text: &mut String) {
        match node {
            Node::Level(level) => {
                for child in self.docs(level) {
                    self.flat(child, text);
                }
            }
            Node::Token(token) => text.push_str(self.token_text(token)),
            Node::Space => text.push(' '),
            Node::Break(index) => text.push_str(self.break_op(index).map_or("", |op| op.flat)),
            Node::Tok(index) => self.flat_tok(index, text),
        }
    }

    fn range(&self, node: Node) -> Option<(usize, usize)> {
        let singleton = |index: Option<usize>| index.map(|index| (index, index.saturating_add(1)));
        match node {
            Node::Level(level) => self
                .docs(level)
                .into_iter()
                .filter_map(|child| self.range(child))
                .reduce(|(low, high), (other_low, other_high)| (low.min(other_low), high.max(other_high))),
            Node::Token(token) => singleton(
                self.token_op(token)
                    .and_then(|op| self.input.token_tok(op.token).index),
            ),
            Node::Space | Node::Break(_) => None,
            Node::Tok(index) => singleton(self.tok_of(index).and_then(|tok| tok.index)),
        }
    }

    pub fn write(&self, output: &mut JavaOutput<'_>) {
        self.write_node(Node::Level(ROOT), output);
    }

    fn write_level(&self, level: usize, output: &mut JavaOutput<'_>) {
        if self.levels.get(level).is_some_and(|level| level.one_line) {
            let mut text = String::new();
            self.flat(Node::Level(level), &mut text);
            output.append(&text, self.range(Node::Level(level)));
            return;
        }
        for child in self.docs(level) {
            self.write_node(child, output);
        }
    }

    fn write_node(&self, node: Node, output: &mut JavaOutput<'_>) {
        match node {
            Node::Level(level) => self.write_level(level, output),
            Node::Token(token) => output.append(self.token_text(token), self.range(node)),
            Node::Space => output.append(" ", None),
            Node::Break(index) => {
                let Some(break_doc) = self.breaks.get(index) else {
                    return;
                };
                if break_doc.broken {
                    output.append("\n", None);
                    output.indent(usize::try_from(break_doc.new_indent).unwrap_or_default());
                } else {
                    output.append(break_doc.op.flat, None);
                }
            }
            Node::Tok(index) => {
                let text = self.toks.get(index).map_or("", |tok_doc| tok_doc.text.as_str());
                output.append(text, self.range(node));
            }
        }
    }
}
