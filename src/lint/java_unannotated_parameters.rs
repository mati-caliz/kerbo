use tree_sitter::Node;

use super::java::text;
use super::java_owner::{NullMarking, null_marking_of};
use crate::syntax::fields::{NAME_FIELD, PARAMETERS_FIELD};
use crate::syntax::named_children;

const IDENTIFIER: &str = "identifier";
const CALLABLES: &[&str] = &[
    "method_declaration",
    "constructor_declaration",
    "lambda_expression",
];
const SCOPE_LIMITS: &[&str] = &["class_body", "interface_body", "enum_body", "program"];
const PARAMETERS: &[&str] = &["formal_parameter", "spread_parameter"];
const MODIFIERS: &str = "modifiers";
const ANNOTATIONS: &[&str] = &["annotation", "marker_annotation"];

// Si el identificador nombra un parámetro, del método o de la lambda que lo encierra, escrito sin
// ninguna anotación y fuera de un `@NullMarked` (ahí sería no nulo).
pub(super) fn is_unannotated_parameter(identifier: Node<'_>, source: &[u8]) -> bool {
    if identifier.kind() != IDENTIFIER {
        return false;
    }
    let name = text(identifier, source);
    for scope in std::iter::successors(identifier.parent(), Node::parent) {
        if SCOPE_LIMITS.contains(&scope.kind()) {
            return false;
        }
        if !CALLABLES.contains(&scope.kind()) {
            continue;
        }
        let Some(parameters) = scope.child_by_field_name(PARAMETERS_FIELD) else {
            continue;
        };
        if parameters.kind() == IDENTIFIER {
            if text(parameters, source) == name {
                return null_marking_of(scope, source) != NullMarking::Marked;
            }
            continue;
        }
        for parameter in named_children(parameters) {
            let declared = if parameter.kind() == IDENTIFIER {
                Some(parameter)
            } else if PARAMETERS.contains(&parameter.kind()) {
                parameter.child_by_field_name(NAME_FIELD)
            } else {
                None
            };
            if declared.is_some_and(|declared| text(declared, source) == name) {
                return !is_annotated(parameter) && null_marking_of(scope, source) != NullMarking::Marked;
            }
        }
    }
    false
}

fn is_annotated(parameter: Node<'_>) -> bool {
    named_children(parameter)
        .into_iter()
        .filter(|child| child.kind() == MODIFIERS)
        .flat_map(named_children)
        .any(|modifier| ANNOTATIONS.contains(&modifier.kind()))
}
