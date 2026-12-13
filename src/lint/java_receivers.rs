use std::collections::HashMap;
use std::collections::hash_map::Entry;

use tree_sitter::Node;

use super::java::{NAME_FIELD, text};
use super::java_receiver_arguments::getter_type;
use super::java_type_bounds::bounded_type;
use crate::syntax::fields::{FIELD_FIELD, OBJECT_FIELD, PARAMETERS_FIELD, TYPE_FIELD};
use crate::syntax::{descendants, named_children};

pub use super::java_static_imports::StaticImports;
use crate::syntax::named_children_of;

const TYPE_DECLARATIONS: &[&str] = &[
    "class_declaration",
    "enum_declaration",
    "record_declaration",
    "interface_declaration",
];
const VARIABLE_OWNERS: &[&str] = &[
    "local_variable_declaration",
    "field_declaration",
    "constant_declaration",
];
const NAMED_VARIABLES: &[&str] = &["formal_parameter", "enhanced_for_statement", "resource"];
const VARIABLE_DECLARATOR: &str = "variable_declarator";
const METHODS: &[&str] = &[
    "method_declaration",
    "constructor_declaration",
    "lambda_expression",
];
const CREATION: &str = "object_creation_expression";
const MEMBER_BODIES: &[&str] = &["class_body", "interface_body", "enum_body_declarations"];
const RECORD: &str = "record_declaration";
const CLASS_BODY: &str = "class_body";
const PROGRAM: &str = "program";
const IDENTIFIER: &str = "identifier";
const INVOCATION: &str = "method_invocation";
const FIELD_ACCESS: &str = "field_access";
const THIS: &str = "this";
const SUPERCLASS: &str = "superclass";
const INTERFACES_FIELD: &str = "interfaces";
const EXTENDED_INTERFACES: &str = "extends_interfaces";
const TYPE_LIST: &str = "type_list";
const INFERRED: &str = "var";
const LAMBDA: &str = "lambda_expression";
const INFERRED_PARAMETERS: &str = "inferred_parameters";
const GENERIC_OPEN: char = '<';
const QUALIFIER_SEPARATOR: char = '.';
const ARRAY_OPEN: char = '[';
const TYPE_ARGUMENTS: &str = "type_arguments";
const WILDCARD: &str = "wildcard";
const EXTENDS_KEYWORD: &str = "extends";
const ANNOTATION: &str = "annotation";
const MARKER_ANNOTATION: &str = "marker_annotation";
pub const UNKNOWN_TYPE_ARGUMENT: &str = "?";

// Dónde empieza a buscarse el método de una llamada: en un tipo conocido (`repo.buscar()` con
// `Repositorio repo`, o `Clase.metodo()`), en las clases que encierran la llamada (`metodo()` o
// `this.metodo()`), o en ninguna parte que se sepa sin compilar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Receiver {
    Unknown,
    Type(String),
    Scope(Vec<String>),
}

// Por nombre, el tipo con que se declara cada variable, parámetro o campo de la clase de nivel
// superior; si el mismo nombre se declara con tipos distintos (o con `var`), no se sabe.
pub type Variables = HashMap<String, Option<String>>;

pub fn variable_types(nodes: &[Node<'_>], source: &[u8]) -> Variables {
    let mut variables = Variables::new();
    let mut declare = |variable: Node<'_>, written: Option<Node<'_>>| {
        let declared = written
            .map(|node| bounded_type(node, simple_type_name(text(node, source)), source))
            .filter(|declared| declared != INFERRED);
        match variables.entry(text(variable, source).to_owned()) {
            Entry::Vacant(entry) => {
                entry.insert(declared);
            }
            Entry::Occupied(mut entry) if *entry.get() != declared => {
                entry.insert(None);
            }
            Entry::Occupied(_) => {}
        }
    };
    for (variable, written) in nodes.iter().flat_map(|node| declared_by(*node)) {
        declare(variable, written);
    }
    variables
}

// Los argumentos de tipo con que se declara una variable (`List<Fallo> fallos` da `Fallo`), mirando
// primero el método que la usa y después la clase de nivel superior, como `variable_types`. Si se
// declara con argumentos distintos, no se sabe.
pub fn declared_arguments(usage: Node<'_>, name: &str, source: &[u8]) -> Option<Vec<String>> {
    let method = ancestors(usage).find(|node| METHODS.contains(&node.kind()));
    let top_level = ancestors(usage)
        .filter(|node| TYPE_DECLARATIONS.contains(&node.kind()))
        .last();
    [method, top_level]
        .into_iter()
        .flatten()
        .find_map(|scope| arguments_in(scope, name, source))
        .filter(|arguments| !arguments.is_empty())
}

// El nombre simple del tipo con que se declara la variable que se usa, salvo que sea `var`.
pub fn declared_simple_type(usage: Node<'_>, name: &str, source: &[u8]) -> Option<String> {
    declared_type(usage, name, source)
        .map(|written| simple_type_name(text(written, source)))
        .filter(|declared| declared != INFERRED)
}

// El tipo escrito con que se declara una variable: en la lambda o el método que la usa más cercano
// que la declare, si no entre los campos de las clases que encierran el uso (de la más cercana a
// la de nivel superior). Si ahí se declara con tipos distintos o sin tipo escrito, no se sabe.
pub fn declared_type<'tree>(usage: Node<'tree>, name: &str, source: &[u8]) -> Option<Node<'tree>> {
    let declarations = ancestors(usage)
        .map(|scope| {
            scope_declarations(scope)
                .into_iter()
                .filter(|(variable, _)| text(*variable, source) == name)
                .map(|(_, written)| written)
                .collect::<Vec<_>>()
        })
        .find(|found| !found.is_empty())?;
    let first = declarations.first().copied().flatten()?;
    declarations
        .iter()
        .all(|written| written.is_some_and(|other| text(other, source) == text(first, source)))
        .then_some(first)
}

// Lo que declara un alcance: todo lo de adentro de un método o una lambda, sólo los campos del
// cuerpo de una clase, y los componentes de un record.
fn scope_declarations(scope: Node<'_>) -> Vec<(Node<'_>, Option<Node<'_>>)> {
    match scope.kind() {
        kind if METHODS.contains(&kind) => descendants(scope).into_iter().flat_map(declared_by).collect(),
        kind if MEMBER_BODIES.contains(&kind) => {
            named_children(scope).into_iter().flat_map(declared_by).collect()
        }
        RECORD => named_children_of(scope, PARAMETERS_FIELD)
            .into_iter()
            .flat_map(declared_by)
            .collect(),
        _ => Vec::new(),
    }
}

fn ancestors(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    std::iter::successors(node.parent(), Node::parent)
}

fn arguments_in(scope: Node<'_>, name: &str, source: &[u8]) -> Option<Vec<String>> {
    let mut found: Option<Vec<String>> = None;
    for (variable, written) in descendants(scope).into_iter().flat_map(declared_by) {
        if text(variable, source) != name {
            continue;
        }
        let arguments = written
            .map(|node| type_arguments(node, source))
            .unwrap_or_default();
        match &found {
            Some(known) if *known != arguments => return Some(Vec::new()),
            Some(_) => {}
            None => found = Some(arguments),
        }
    }
    found
}

// Las variables que declara un nodo, con el tipo escrito si lo tiene.
pub fn declared_by(node: Node<'_>) -> Vec<(Node<'_>, Option<Node<'_>>)> {
    if VARIABLE_OWNERS.contains(&node.kind()) {
        let written = node.child_by_field_name(TYPE_FIELD);
        return named_children(node)
            .into_iter()
            .filter(|child| child.kind() == VARIABLE_DECLARATOR)
            .filter_map(|declarator| declarator.child_by_field_name(NAME_FIELD))
            .map(|variable| (variable, written))
            .collect();
    }
    if node.kind() == LAMBDA {
        return inferred_parameters(node)
            .into_iter()
            .map(|variable| (variable, None))
            .collect();
    }
    if NAMED_VARIABLES.contains(&node.kind()) {
        return node
            .child_by_field_name(NAME_FIELD)
            .map(|variable| (variable, node.child_by_field_name(TYPE_FIELD)))
            .into_iter()
            .collect();
    }
    Vec::new()
}

// Los parámetros de una lambda sin tipo escrito (`x -> ...`, `(a, b) -> ...`).
pub fn inferred_parameters(lambda: Node<'_>) -> Vec<Node<'_>> {
    let Some(parameters) = lambda.child_by_field_name(PARAMETERS_FIELD) else {
        return Vec::new();
    };
    match parameters.kind() {
        IDENTIFIER => vec![parameters],
        INFERRED_PARAMETERS => named_children(parameters)
            .into_iter()
            .filter(|child| child.kind() == IDENTIFIER)
            .collect(),
        _ => Vec::new(),
    }
}

pub fn receiver_of(invocation: Node<'_>, source: &[u8], variables: &Variables) -> Receiver {
    let Some(object) = invocation.child_by_field_name(OBJECT_FIELD) else {
        return Receiver::Scope(enclosing_types(invocation, source));
    };
    match object.kind() {
        THIS => Receiver::Scope(enclosing_types(invocation, source)),
        IDENTIFIER => {
            let name = text(object, source);
            match variables.get(name) {
                Some(Some(declared)) => Receiver::Type(declared.clone()),
                None if name.starts_with(|first: char| first.is_ascii_uppercase()) => {
                    Receiver::Type(name.to_owned())
                }
                Some(None) => {
                    declared_simple_type(object, name, source).map_or(Receiver::Unknown, Receiver::Type)
                }
                None => Receiver::Unknown,
            }
        }
        FIELD_ACCESS
            if object
                .child_by_field_name(OBJECT_FIELD)
                .is_some_and(|owner| owner.kind() == THIS) =>
        {
            object
                .child_by_field_name(FIELD_FIELD)
                .and_then(|field| variables.get(text(field, source)).cloned().flatten())
                .map_or(Receiver::Unknown, Receiver::Type)
        }
        FIELD_ACCESS => {
            qualified_type_receiver(invocation, source, variables).map_or(Receiver::Unknown, Receiver::Type)
        }
        INVOCATION => getter_type(object, source)
            .map(|written| simple_type_name(text(written, source)))
            .map_or(Receiver::Unknown, Receiver::Type),
        _ => Receiver::Unknown,
    }
}

// Las clases que encierran un nodo, de la más cercana a la más lejana; una clase anónima cuenta
// como el tipo que crea.
pub fn enclosing_types(node: Node<'_>, source: &[u8]) -> Vec<String> {
    let mut types = Vec::new();
    let mut current = node.parent();
    while let Some(candidate) = current {
        let kind = candidate.kind();
        if kind == PROGRAM {
            break;
        }
        if TYPE_DECLARATIONS.contains(&kind) {
            types.extend(
                candidate
                    .child_by_field_name(NAME_FIELD)
                    .map(|name| text(name, source).to_owned()),
            );
        } else if kind == CREATION
            && named_children(candidate)
                .iter()
                .any(|child| child.kind() == CLASS_BODY)
        {
            types.extend(
                candidate
                    .child_by_field_name(TYPE_FIELD)
                    .map(|written| simple_type_name(text(written, source))),
            );
        }
        current = candidate.parent();
    }
    types
}

// Los padres que declara un tipo: la clase que extiende y las interfaces que implementa o
// extiende, por nombre simple.
pub fn supertypes(declaration: Node<'_>, source: &[u8]) -> Vec<String> {
    supertype_nodes(declaration)
        .into_iter()
        .map(|written| simple_type_name(text(written, source)))
        .collect()
}

pub fn supertype_nodes(declaration: Node<'_>) -> Vec<Node<'_>> {
    [SUPERCLASS, INTERFACES_FIELD]
        .iter()
        .filter_map(|field| declaration.child_by_field_name(field))
        .chain(
            named_children(declaration)
                .into_iter()
                .filter(|child| child.kind() == EXTENDED_INTERFACES || child.kind() == SUPERCLASS),
        )
        .flat_map(|clause| {
            named_children(clause).into_iter().flat_map(|child| {
                if child.kind() == TYPE_LIST {
                    named_children(child)
                } else {
                    vec![child]
                }
            })
        })
        .collect()
}

// Un receptor escrito con el paquete (`org.junit.Assume.assumeTrue(...)`): una cadena de nombres que
// arranca en minúscula sin ser una variable y termina en un tipo.
pub fn qualified_type_receiver(invocation: Node<'_>, source: &[u8], variables: &Variables) -> Option<String> {
    let object = invocation.child_by_field_name(OBJECT_FIELD)?;
    let mut segments = Vec::new();
    let mut current = object;
    while current.kind() == FIELD_ACCESS {
        segments.push(text(current.child_by_field_name(FIELD_FIELD)?, source));
        current = current.child_by_field_name(OBJECT_FIELD)?;
    }
    let root = text(current, source);
    let is_package = current.kind() == IDENTIFIER
        && !variables.contains_key(root)
        && root.starts_with(|first: char| first.is_ascii_lowercase());
    let names_type = segments
        .first()
        .is_some_and(|last| last.starts_with(|first: char| first.is_ascii_uppercase()));
    (is_package && names_type).then(|| text(object, source).to_owned())
}

// La clase que crea un `new`: con el paquete si se escribió con él (`new java.io.File(..)`), si no
// por su nombre simple.
pub fn created_class_name(written: &str) -> String {
    let without_arguments = written.split(GENERIC_OPEN).next().unwrap_or(written).trim();
    if without_arguments.contains(QUALIFIER_SEPARATOR)
        && without_arguments.starts_with(|first: char| first.is_ascii_lowercase())
    {
        without_arguments.to_owned()
    } else {
        simple_type_name(written)
    }
}

pub fn simple_type_name(written: &str) -> String {
    let without_arguments = written.split(GENERIC_OPEN).next().unwrap_or(written);
    let without_arrays = without_arguments
        .split(ARRAY_OPEN)
        .next()
        .unwrap_or(without_arguments);
    without_arrays
        .rsplit(QUALIFIER_SEPARATOR)
        .next()
        .unwrap_or(without_arrays)
        .trim()
        .to_owned()
}

// Los argumentos de primer nivel de un tipo escrito (`Map<String, List<Fallo>>` da `String` y
// `List`). De `? extends X` se lee `X`; un `?` suelto o un `? super X` no dicen qué sale.
pub fn type_arguments(written: Node<'_>, source: &[u8]) -> Vec<String> {
    named_children(written)
        .into_iter()
        .filter(|child| child.kind() == TYPE_ARGUMENTS)
        .flat_map(named_children)
        .map(|argument| argument_name(argument, source))
        .collect()
}

fn argument_name(argument: Node<'_>, source: &[u8]) -> String {
    if argument.kind() != WILDCARD {
        return simple_type_name(text(argument, source));
    }
    let extends = argument
        .children(&mut argument.walk())
        .any(|child| child.kind() == EXTENDS_KEYWORD);
    named_children(argument)
        .into_iter()
        .rfind(|child| child.kind() != ANNOTATION && child.kind() != MARKER_ANNOTATION)
        .filter(|_| extends)
        .map_or_else(
            || UNKNOWN_TYPE_ARGUMENT.to_owned(),
            |bound| simple_type_name(text(bound, source)),
        )
}
