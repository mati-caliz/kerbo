use crate::syntax::leaves_and_comments;
use tree_sitter::Node;

// Los tokens del archivo en orden, sin comentarios, para `getTokenBefore`, `getTokenAfter` y
// `getCommentsBefore`. Un token es una hoja del árbol que ocupa al menos un byte.
pub struct TokenIndex<'tree> {
    tokens: Vec<Node<'tree>>,
    comments: Vec<Node<'tree>>,
}

impl<'tree> TokenIndex<'tree> {
    pub fn new(root: Node<'tree>) -> Self {
        let (mut tokens, comments) = leaves_and_comments(root);
        tokens.retain(|leaf| leaf.end_byte() > leaf.start_byte());
        Self { tokens, comments }
    }

    pub fn token_before(&self, offset: usize) -> Option<Node<'tree>> {
        let index = self.tokens.partition_point(|token| token.end_byte() <= offset);
        index
            .checked_sub(1)
            .and_then(|previous| self.tokens.get(previous))
            .copied()
    }

    // Los tokens desde la posición en adelante, en orden.
    pub fn tokens_after(&self, offset: usize) -> impl Iterator<Item = Node<'tree>> + '_ {
        let index = self.tokens.partition_point(|token| token.start_byte() < offset);
        self.tokens.get(index..).unwrap_or_default().iter().copied()
    }

    // Los comentarios entre el token anterior y la posición, en orden.
    pub fn comments_before(&self, offset: usize) -> Vec<Node<'tree>> {
        let from = self.token_before(offset).map_or(0, |token| token.end_byte());
        self.comments
            .iter()
            .copied()
            .filter(|comment| comment.start_byte() >= from && comment.end_byte() <= offset)
            .collect()
    }
}
