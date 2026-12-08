use tree_sitter::Node;

use super::nodes::{BINARY, LEFT_FIELD, RIGHT_FIELD, operator, text, without_parentheses};
use crate::syntax::leaves_and_comments;

pub const AND: &str = "&&";
pub const OR: &str = "||";
const NULLISH: &str = "??";
const LOGICAL: &str = "logical_expression";

pub fn estree_kind<'tree>(node: Node<'tree>, source: &[u8]) -> &'tree str {
    let node = without_parentheses(node);
    if node.kind() == BINARY && [AND, OR, NULLISH].contains(&operator(node, source)) {
        LOGICAL
    } else {
        node.kind()
    }
}

pub fn logical_operands<'tree>(
    node: Node<'tree>,
    wanted: &str,
    source: &[u8],
) -> Option<(Node<'tree>, Node<'tree>)> {
    let node = without_parentheses(node);
    if node.kind() != BINARY || operator(node, source) != wanted {
        return None;
    }
    Some((
        without_parentheses(node.child_by_field_name(LEFT_FIELD)?),
        without_parentheses(node.child_by_field_name(RIGHT_FIELD)?),
    ))
}

pub fn equal_tokens(left: Node<'_>, right: Node<'_>, source: &[u8]) -> bool {
    let left = without_parentheses(left);
    let right = without_parentheses(right);
    let left_tokens = leaves_and_comments(left)
        .0
        .into_iter()
        .map(|leaf| text(leaf, source));
    let right_tokens = leaves_and_comments(right)
        .0
        .into_iter()
        .map(|leaf| text(leaf, source));
    left_tokens.eq(right_tokens)
}
