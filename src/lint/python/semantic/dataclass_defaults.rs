use tree_sitter::Node;

use super::classes::{CLASS_VAR, SeenModules, annotation_is, assignments, dataclass_decorator};
use super::model::Resolution;
use super::mutability::Resolver;
use crate::lint::python::Report;
use crate::lint::python::ast::dotted_name;
use crate::lint::python::ast::undecorated;
use crate::lint::python::ast::{
    ARGUMENTS_FIELD, BODY_FIELD, CALL, FUNCTION, FUNCTION_FIELD, IDENTIFIER, KEYWORD_ARGUMENT, NAME_FIELD,
    TRUE, VALUE_FIELD, named, text, unparenthesized,
};
use crate::rules::PythonRule;

const DATACLASS_FIELDS: [&str; 5] = [
    "dataclasses.field",
    "attrs.field",
    "attr.ib",
    "attr.attrib",
    "attr.field",
];
const DESCRIPTOR_METHODS: [&str; 3] = ["__get__", "__set__", "__delete__"];
const FROZEN: &str = "frozen";

// RUF009: `campo: list = armar()` en una dataclass, una llamada que se evalúa una sola vez y comparten
// todas las instancias. Como ruff, salvo `field(...)`, tipos o funciones inmutables, `ClassVar`,
// descriptores, `NewType` de algo inmutable y dataclasses congeladas.
pub fn dataclass_call_defaults(
    resolver: &Resolver<'_, '_>,
    seen: &SeenModules,
    class: Node<'_>,
) -> Vec<Report> {
    assignments(class)
        .into_iter()
        .filter_map(|assignment| {
            let annotation = assignment.annotation?;
            let call = unparenthesized(assignment.value);
            let function = call
                .child_by_field_name(FUNCTION_FIELD)
                .filter(|_| call.kind() == CALL)?;
            let exempt = resolver
                .qualified(function)
                .is_some_and(|name| DATACLASS_FIELDS.contains(&name.as_str()))
                || resolver.is_immutable_annotation(annotation)
                || (seen.typing && annotation_is(resolver, annotation, CLASS_VAR))
                || resolver.is_immutable_function(function)
                || resolver.is_immutable_new_type(function)
                || local_class(resolver, function).is_some_and(|local| {
                    is_descriptor(local, resolver.source) || is_frozen_dataclass(resolver, local)
                });
            let name = dotted_name(function, resolver.source).unwrap_or_default();
            (!exempt).then(|| Report::at(PythonRule::RUF009, call, &name))
        })
        .collect()
}

// La clase del archivo a la que apunta un nombre, desde donde está la dataclass.
fn local_class<'tree>(resolver: &Resolver<'_, 'tree>, function: Node<'_>) -> Option<Node<'tree>> {
    if function.kind() != IDENTIFIER {
        return None;
    }
    let Resolution::Binding(id) = resolver
        .model
        .lookup_from(resolver.scope, text(function, resolver.source))
    else {
        return None;
    };
    resolver.model.class_definition(id)
}

fn is_descriptor(class: Node<'_>, source: &[u8]) -> bool {
    class
        .child_by_field_name(BODY_FIELD)
        .map(named)
        .unwrap_or_default()
        .into_iter()
        .map(undecorated)
        .filter(|statement| statement.kind() == FUNCTION)
        .filter_map(|function| function.child_by_field_name(NAME_FIELD))
        .any(|name| DESCRIPTOR_METHODS.contains(&text(name, source)))
}

fn is_frozen_dataclass(resolver: &Resolver<'_, '_>, class: Node<'_>) -> bool {
    dataclass_decorator(resolver, class)
        .filter(|decorator| decorator.kind() == CALL)
        .and_then(|call| call.child_by_field_name(ARGUMENTS_FIELD))
        .map(named)
        .unwrap_or_default()
        .into_iter()
        .filter(|argument| argument.kind() == KEYWORD_ARGUMENT)
        .any(|keyword| {
            keyword
                .child_by_field_name(NAME_FIELD)
                .is_some_and(|name| text(name, resolver.source) == FROZEN)
                && keyword
                    .child_by_field_name(VALUE_FIELD)
                    .is_some_and(|value| value.kind() == TRUE)
        })
}
