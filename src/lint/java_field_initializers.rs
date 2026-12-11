use tree_sitter::Node;

use super::java::{CONSTRUCTOR, has_modifier, text};
use super::java_chains::origin_chain;
use super::java_null_flow::NullOrigin;
use super::java_nullable_fields::nullable_parameters;
use super::java_receivers::Variables;
use crate::syntax::fields::{
    BODY_FIELD, FIELD_FIELD, LEFT_FIELD, NAME_FIELD, OBJECT_FIELD, OPERATOR_FIELD, PARAMETERS_FIELD,
    RIGHT_FIELD, VALUE_FIELD,
};
use crate::syntax::{descendants, named_children, named_children_of};

const FINAL: &str = "final";
const TRANSIENT: &str = "transient";
const STATIC: &str = "static";
const METHOD: &str = "method_declaration";
const CLASS_BODY: &str = "class_body";
const ENUM_BODY_DECLARATIONS: &str = "enum_body_declarations";
const INSTANCE_INITIALIZER: &str = "block";
const STATIC_INITIALIZER: &str = "static_initializer";
const ASSIGNMENT: &str = "assignment_expression";
const ASSIGN: &str = "=";
const IDENTIFIER: &str = "identifier";
const FIELD_ACCESS: &str = "field_access";
const THIS: &str = "this";
const NULL: &str = "null_literal";
const INVOCATION: &str = "method_invocation";
const PARENTHESIZED: &str = "parenthesized_expression";
const CAST: &str = "cast_expression";
const ANONYMOUS_CLASS_OWNER: &str = "object_creation_expression";
const LOCAL_CLASS_OWNER: &str = "class_declaration";
const ENUM_CONSTANT: &str = "enum_constant";
const BLOCK_PARENTS: &[&str] = &["block", "constructor_body"];
const REQUIRE_NON_NULL: &str = "requireNonNull";
const OBJECTS: &str = "Objects";

// Lo que se sabe de un campo `final` (no `transient`) por sus inicializadores, como
// `getNullabilityFromFieldInitializers` de IntelliJ: si tiene uno escrito en la declaración y los
// valores que pueden ser null que le dan la declaración, los constructores o los bloques de
// inicialización.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldInitializers {
    pub direct: bool,
    pub null_values: Vec<NullOrigin>,
}

pub fn field_initializers(name_node: Node<'_>, source: &[u8], variables: &Variables) -> FieldInitializers {
    let Some(declarator) = name_node.parent() else {
        return FieldInitializers::default();
    };
    let Some(declaration) = declarator.parent() else {
        return FieldInitializers::default();
    };
    if !has_modifier(declaration, FINAL) || has_modifier(declaration, TRANSIENT) {
        return FieldInitializers::default();
    }
    if let Some(value) = declarator.child_by_field_name(VALUE_FIELD) {
        return FieldInitializers {
            direct: true,
            null_values: null_value(value, None, source, variables).into_iter().collect(),
        };
    }
    let field = text(name_node, source);
    let null_values = declaration
        .parent()
        .map(named_children)
        .unwrap_or_default()
        .into_iter()
        .filter(|member| [CONSTRUCTOR, INSTANCE_INITIALIZER, STATIC_INITIALIZER].contains(&member.kind()))
        .flat_map(|member| assigned_values(member, field, source))
        .filter_map(|(value, member)| null_value(value, Some(member), source, variables))
        .collect();
    FieldInitializers {
        direct: false,
        null_values,
    }
}

fn assigned_values<'tree>(
    member: Node<'tree>,
    field: &str,
    source: &[u8],
) -> Vec<(Node<'tree>, Node<'tree>)> {
    let parameters = parameter_names(member, source);
    descendants(member)
        .into_iter()
        .filter(|node| node.kind() == ASSIGNMENT)
        .filter(|assignment| {
            assignment
                .child_by_field_name(OPERATOR_FIELD)
                .is_some_and(|operator| text(operator, source) == ASSIGN)
        })
        .filter(|assignment| {
            assignment
                .child_by_field_name(LEFT_FIELD)
                .is_some_and(|left| writes_field(left, field, &parameters, source))
        })
        .filter_map(|assignment| assignment.child_by_field_name(RIGHT_FIELD))
        .map(|value| (value, member))
        .collect()
}

fn writes_field(left: Node<'_>, field: &str, parameters: &[String], source: &[u8]) -> bool {
    match left.kind() {
        IDENTIFIER => text(left, source) == field && !parameters.iter().any(|name| name == field),
        FIELD_ACCESS => {
            left.child_by_field_name(OBJECT_FIELD)
                .is_some_and(|object| object.kind() == THIS)
                && left
                    .child_by_field_name(FIELD_FIELD)
                    .is_some_and(|name| text(name, source) == field)
        }
        _ => false,
    }
}

fn parameter_names(member: Node<'_>, source: &[u8]) -> Vec<String> {
    named_children_of(member, PARAMETERS_FIELD)
        .into_iter()
        .filter_map(|parameter| parameter.child_by_field_name(NAME_FIELD))
        .map(|name| text(name, source).to_owned())
        .collect()
}

// Si el valor puede ser null para `getExpressionNullability`: un `null` escrito, una llamada (el
// índice sabe si puede devolverlo) o un parámetro `@Nullable` del constructor.
fn null_value(
    value: Node<'_>,
    member: Option<Node<'_>>,
    source: &[u8],
    variables: &Variables,
) -> Option<NullOrigin> {
    match value.kind() {
        NULL => Some(NullOrigin::Literal),
        INVOCATION => origin_chain(value, source, variables).map(|chain| NullOrigin::Call(Box::new(chain))),
        PARENTHESIZED => named_children(value)
            .first()
            .and_then(|inner| null_value(*inner, member, source, variables)),
        CAST => value
            .child_by_field_name(VALUE_FIELD)
            .and_then(|operand| null_value(operand, member, source, variables)),
        ASSIGNMENT => value
            .child_by_field_name(RIGHT_FIELD)
            .and_then(|right| null_value(right, member, source, variables)),
        IDENTIFIER => member
            .filter(|constructor| constructor.kind() == CONSTRUCTOR)
            .filter(|constructor| {
                nullable_parameters(*constructor, source)
                    .iter()
                    .any(|name| name == text(value, source))
            })
            .map(|_| NullOrigin::Annotated),
        _ => None,
    }
}

// Si el método donde se lee el campo confía en lo que le asignan los constructores, como
// `FieldChecker` de IntelliJ: un método de instancia (no constructor) de una clase cuyos
// constructores no llaman a nada (salvo `this(..)`, `super(..)` y `Objects.requireNonNull`), y si
// la clase es anónima o local, también el método que la encierra.
pub fn trusts_constructor_values(scope: Node<'_>, source: &[u8]) -> bool {
    let Some(method) = std::iter::successors(Some(scope), Node::parent)
        .find(|node| node.kind() == METHOD || node.kind() == CONSTRUCTOR)
    else {
        return false;
    };
    if method.kind() == CONSTRUCTOR || has_modifier(method, STATIC) {
        return false;
    }
    let Some(body) = method
        .parent()
        .filter(|body| body.kind() == CLASS_BODY || body.kind() == ENUM_BODY_DECLARATIONS)
    else {
        return false;
    };
    if constructors_call_methods(body, source) {
        return false;
    }
    match body.parent() {
        Some(owner) if owner.kind() == ANONYMOUS_CLASS_OWNER => trusts_constructor_values(owner, source),
        Some(owner) if is_local_class(owner) => trusts_constructor_values(owner, source),
        Some(owner)
            if owner
                .parent()
                .is_some_and(|parent| parent.kind() == ENUM_CONSTANT) =>
        {
            false
        }
        _ => true,
    }
}

fn is_local_class(owner: Node<'_>) -> bool {
    owner.kind() == LOCAL_CLASS_OWNER
        && owner
            .parent()
            .is_some_and(|parent| BLOCK_PARENTS.contains(&parent.kind()))
}

fn constructors_call_methods(body: Node<'_>, source: &[u8]) -> bool {
    named_children(body)
        .into_iter()
        .filter(|member| member.kind() == CONSTRUCTOR)
        .filter_map(|constructor| constructor.child_by_field_name(BODY_FIELD))
        .flat_map(descendants)
        .filter(|node| node.kind() == INVOCATION)
        .any(|call| !is_require_non_null(call, source))
}

fn is_require_non_null(call: Node<'_>, source: &[u8]) -> bool {
    call.child_by_field_name(NAME_FIELD)
        .is_some_and(|name| text(name, source) == REQUIRE_NON_NULL)
        && call
            .child_by_field_name(OBJECT_FIELD)
            .is_none_or(|object| text(object, source) == OBJECTS)
}
