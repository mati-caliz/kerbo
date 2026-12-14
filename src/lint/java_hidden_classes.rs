use tree_sitter::Node;

use super::java::{PRIVATE, has_modifier, text};
use super::java_receivers::simple_type_name;
use crate::syntax::descendants;
use crate::syntax::fields::{NAME_FIELD, TYPE_FIELD};

const BLOCK: &str = "block";
const INTERFACE: &str = "interface_declaration";
const SUPERCLASS: &str = "superclass";
const CREATION: &str = "object_creation_expression";
const CLASS_BODY: &str = "class_body";

// Como `getInferenceMode` de IntelliJ: una clase privada (no interfaz) o local que nadie extiende en
// el archivo, ni con una anónima, tiene sus métodos cerrados aunque no sean `final`.
pub(super) fn is_unextended_hidden_class(owner: Node<'_>, source: &[u8]) -> bool {
    let is_local = owner.parent().is_some_and(|parent| parent.kind() == BLOCK);
    let is_hidden = is_local || (owner.kind() != INTERFACE && has_modifier(owner, PRIVATE));
    let Some(name) = owner.child_by_field_name(NAME_FIELD) else {
        return false;
    };
    is_hidden && !is_extended_in_file(owner, text(name, source), source)
}

fn is_extended_in_file(owner: Node<'_>, name: &str, source: &[u8]) -> bool {
    let root = std::iter::successors(Some(owner), Node::parent)
        .last()
        .unwrap_or(owner);
    descendants(root).into_iter().any(|node| match node.kind() {
        SUPERCLASS => text(node, source)
            .split_whitespace()
            .last()
            .is_some_and(|written| simple_type_name(written) == name),
        CREATION => {
            node.named_children(&mut node.walk())
                .any(|child| child.kind() == CLASS_BODY)
                && node
                    .child_by_field_name(TYPE_FIELD)
                    .is_some_and(|created| simple_type_name(text(created, source)) == name)
        }
        _ => false,
    })
}
