pub use crate::syntax::{children, text};
use tree_sitter::Node;

use crate::syntax::fields::OPERATOR_FIELD;

pub const MODULE: &str = "module";
pub const IDENTIFIER: &str = "identifier";
pub const ATTRIBUTE: &str = "attribute";
pub const SUBSCRIPT: &str = "subscript";
pub const CALL: &str = "call";
pub const STRING: &str = "string";
pub const CONCATENATED_STRING: &str = "concatenated_string";
pub const STRING_START: &str = "string_start";
pub const INTERPOLATION: &str = "interpolation";
pub const COMMENT: &str = "comment";
pub const BLOCK: &str = "block";
pub const PARENTHESIZED: &str = "parenthesized_expression";
pub const TUPLE: &str = "tuple";
pub const LIST: &str = "list";
pub const SET: &str = "set";
pub const LAMBDA: &str = "lambda";
pub const ASSIGNMENT: &str = "assignment";
pub const AUGMENTED_ASSIGNMENT: &str = "augmented_assignment";
pub const EXPRESSION_STATEMENT: &str = "expression_statement";
pub const FUNCTION: &str = "function_definition";
pub const CLASS: &str = "class_definition";
pub const DECORATED: &str = "decorated_definition";
pub const IMPORT: &str = "import_statement";
pub const IMPORT_FROM: &str = "import_from_statement";
pub const FUTURE_IMPORT: &str = "future_import_statement";
pub const ALIASED_IMPORT: &str = "aliased_import";
pub const DOTTED_NAME: &str = "dotted_name";
pub const WILDCARD_IMPORT: &str = "wildcard_import";
pub const COMPARISON: &str = "comparison_operator";
pub const NOT_OPERATOR: &str = "not_operator";
pub const KEYWORD_ARGUMENT: &str = "keyword_argument";
pub const NAME_FIELD: &str = "name";
pub const ALIAS_FIELD: &str = "alias";
pub const BODY_FIELD: &str = "body";
pub const VALUE_FIELD: &str = "value";
pub const LEFT_FIELD: &str = "left";
pub const RIGHT_FIELD: &str = "right";
pub const TYPE_FIELD: &str = "type";
pub const OPERATORS_FIELD: &str = "operators";
pub const ARGUMENT_FIELD: &str = "argument";
pub const FUNCTION_FIELD: &str = "function";
pub const ARGUMENTS_FIELD: &str = "arguments";
pub const OBJECT_FIELD: &str = "object";
pub const ATTRIBUTE_FIELD: &str = "attribute";
pub const SUBSCRIPT_FIELD: &str = "subscript";
pub const MODULE_NAME_FIELD: &str = "module_name";
pub const NONE: &str = "none";
pub const TRUE: &str = "true";
pub const FALSE: &str = "false";

pub const MODULE_SEPARATOR: char = '.';
pub const UNION_TYPE: &str = "union_type";
const BINARY_OPERATOR: &str = "binary_operator";
const BIT_OR: &str = "|";
const KEYWORDS: [&str; 35] = [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def",
    "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is",
    "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
];

pub fn named(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .collect()
}

pub fn fields<'tree>(node: Node<'tree>, field: &str) -> Vec<Node<'tree>> {
    let mut cursor = node.walk();
    node.children_by_field_name(field, &mut cursor).collect()
}

pub fn unparenthesized(node: Node<'_>) -> Node<'_> {
    let mut current = node;
    while current.kind() == PARENTHESIZED {
        match named(current).as_slice() {
            [inner] => current = *inner,
            _ => return current,
        }
    }
    current
}

pub fn is_string(node: Node<'_>) -> bool {
    matches!(node.kind(), STRING | CONCATENATED_STRING)
}

pub fn string_prefix<'source>(string: Node<'_>, source: &'source [u8]) -> &'source str {
    string
        .child(0)
        .filter(|start| start.kind() == STRING_START)
        .map(|start| text(start, source).trim_end_matches(['"', '\'']))
        .unwrap_or_default()
}

pub fn is_f_string(string: Node<'_>, source: &[u8]) -> bool {
    string_prefix(string, source).contains(['f', 'F'])
}

// Un f-string o un t-string, que tienen interpolaciones adentro.
pub fn is_interpolated_string(string: Node<'_>, source: &[u8]) -> bool {
    string_prefix(string, source).contains(['f', 'F', 't', 'T'])
}

pub fn is_bytes(string: Node<'_>, source: &[u8]) -> bool {
    string_prefix(string, source).contains(['b', 'B'])
}

pub fn statement_ancestors(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    std::iter::successors(node.parent(), Node::parent)
}

pub fn is_keyword(name: &str) -> bool {
    KEYWORDS.contains(&name)
}

pub fn is_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    let starts = characters
        .next()
        .is_some_and(|first| first == '_' || unicode_ident::is_xid_start(first));
    starts && characters.all(unicode_ident::is_xid_continue) && !KEYWORDS.contains(&name)
}

// Sube desde el nodo mientras el padre sea uno de `containers` (una tupla, una lista): devuelve el
// último que sí lo es (o el nodo) y el primer padre que no.
pub fn climb_containers<'tree>(node: Node<'tree>, containers: &[&str]) -> (Node<'tree>, Option<Node<'tree>>) {
    let mut child = node;
    let mut parent = node.parent();
    while let Some(container) = parent.filter(|container| containers.contains(&container.kind())) {
        child = container;
        parent = container.parent();
    }
    (child, parent)
}

// Si `child` es el que ocupa ese campo de `parent`.
pub fn is_field_of(parent: Node<'_>, field: &str, child: Node<'_>) -> bool {
    parent
        .child_by_field_name(field)
        .is_some_and(|value| value.id() == child.id())
}

// Los destinos de una asignación encadenada (`a = b = valor` da `a` y `b`), de izquierda a derecha.
pub fn chained_targets(assignment: Node<'_>) -> Vec<Node<'_>> {
    let mut targets = Vec::new();
    let mut current = assignment;
    loop {
        targets.extend(current.child_by_field_name(LEFT_FIELD));
        match current.child_by_field_name(RIGHT_FIELD) {
            Some(right) if right.kind() == ASSIGNMENT => current = right,
            _ => return targets,
        }
    }
}

// Los operadores de una comparación encadenada (`a < b <= c` da `<` y `<=`), como están escritos.
pub fn comparison_operators<'source>(comparison: Node<'_>, source: &'source [u8]) -> Vec<&'source str> {
    let mut cursor = comparison.walk();
    comparison
        .children_by_field_name(OPERATORS_FIELD, &mut cursor)
        .map(|operator| text(operator, source))
        .collect()
}

// El argumento `nombre=valor` con ese nombre, entre los de una llamada.
pub fn named_keyword<'tree>(arguments: &[Node<'tree>], keyword: &str, source: &[u8]) -> Option<Node<'tree>> {
    arguments
        .iter()
        .filter(|argument| argument.kind() == KEYWORD_ARGUMENT)
        .find(|argument| {
            argument
                .child_by_field_name(NAME_FIELD)
                .is_some_and(|name| text(name, source) == keyword)
        })
        .copied()
}

// La expresión de la clase `kind` cuando es la única sentencia del bloque `field` de `statement`.
pub fn sole_expression<'tree>(statement: Node<'tree>, field: &str, kind: &str) -> Option<Node<'tree>> {
    let body = named(statement.child_by_field_name(field)?);
    let [only] = body.as_slice() else {
        return None;
    };
    named(*only)
        .first()
        .copied()
        .filter(|expression| only.kind() == EXPRESSION_STATEMENT && expression.kind() == kind)
}

const BINDING_SCOPES: [&str; 4] = [FUNCTION, CLASS, LAMBDA, MODULE];
const ASYNC_KEYWORD: &str = "async";

// La función, clase, lambda o módulo que encierra a `node`: donde viven sus nombres.
pub fn binding_scope(node: Node<'_>) -> Option<Node<'_>> {
    std::iter::successors(node.parent(), Node::parent)
        .find(|ancestor| BINDING_SCOPES.contains(&ancestor.kind()))
}

// `node` está directamente adentro de una función `async`, no de una función común anidada en ella.
pub fn in_async_function(node: Node<'_>, source: &[u8]) -> bool {
    binding_scope(node).is_some_and(|scope| {
        scope.kind() == FUNCTION
            && scope
                .child(0)
                .is_some_and(|first| text(first, source) == ASYNC_KEYWORD)
    })
}

// La clase cuando la función está definida en su cuerpo (aunque sea adentro de un `if`).
pub fn enclosing_class(function: Node<'_>) -> Option<Node<'_>> {
    let holder = function
        .parent()
        .filter(|parent| parent.kind() == DECORATED)
        .unwrap_or(function);
    std::iter::successors(holder.parent(), Node::parent)
        .find(|ancestor| matches!(ancestor.kind(), FUNCTION | CLASS | LAMBDA))
        .filter(|owner| owner.kind() == CLASS)
}

// La definición que está adentro de un `@decorador`, o la sentencia misma si no está decorada.
pub fn undecorated(statement: Node<'_>) -> Node<'_> {
    if statement.kind() == DECORATED {
        statement
            .child_by_field_name(crate::syntax::fields::DEFINITION_FIELD)
            .unwrap_or(statement)
    } else {
        statement
    }
}

// `a.b.c` escrito como nombres y atributos, sin llamadas ni índices.
pub fn dotted_name(node: Node<'_>, source: &[u8]) -> Option<String> {
    let node = unparenthesized(node);
    match node.kind() {
        IDENTIFIER => Some(text(node, source).to_owned()),
        ATTRIBUTE => {
            let object = dotted_name(node.child_by_field_name(OBJECT_FIELD)?, source)?;
            let attribute = text(node.child_by_field_name(ATTRIBUTE_FIELD)?, source);
            Some(format!("{object}{MODULE_SEPARATOR}{attribute}"))
        }
        _ => None,
    }
}

pub fn identifier_children(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    named(node).into_iter().filter(|child| child.kind() == IDENTIFIER)
}

const AS_PATTERN: &str = "as_pattern";

// `open(f) as archivo` sin el `as`: la expresión de un `with`.
pub fn without_alias(value: Node<'_>) -> Node<'_> {
    if value.kind() == AS_PATTERN {
        named(value).first().copied().unwrap_or(value)
    } else {
        value
    }
}

pub fn is_bit_or_operator(node: Node<'_>, source: &[u8]) -> bool {
    node.kind() == BINARY_OPERATOR
        && node
            .child_by_field_name(OPERATOR_FIELD)
            .is_some_and(|operator| text(operator, source) == BIT_OR)
}

// Una unión escrita con `|`, como tipo (`X | Y` en una anotación) o como operador.
pub fn is_union_operator(node: Node<'_>, source: &[u8]) -> bool {
    node.kind() == UNION_TYPE || is_bit_or_operator(node, source)
}
