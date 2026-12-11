use tree_sitter::Node;

use super::java::text;
use super::java_constants::literal_value;
use crate::syntax::fields::{
    ALTERNATIVE_FIELD, BODY_FIELD, CONDITION_FIELD, CONSEQUENCE_FIELD, FIELD_FIELD, LEFT_FIELD, OBJECT_FIELD,
    OPERATOR_FIELD, RIGHT_FIELD, TYPE_FIELD,
};
use crate::syntax::{descendants, named_children};

const VOID: &str = "void_type";
const PURE_INVOCATION: &str = "method_invocation";
const IMPURE_KINDS: &[&str] = &[
    "object_creation_expression",
    "assignment_expression",
    "update_expression",
    "lambda_expression",
    "array_creation_expression",
];
const RETURN: &str = "return_statement";
const RETURN_BOUNDARIES: &[&str] = &["lambda_expression", "class_body"];
const PRIMITIVE_TYPES: &[&str] = &["integral_type", "floating_point_type", "boolean_type"];
const COMMENTS: &[&str] = &["line_comment", "block_comment"];
const IDENTIFIER: &str = "identifier";
const FIELD_ACCESS: &str = "field_access";
const THIS: &str = "this";
const TERNARY: &str = "ternary_expression";
const NULL: &str = "null_literal";
const EQUALS: &str = "==";
const NOT_EQUALS: &str = "!=";

// La forma del tipo que devuelve un método: sólo una referencia puede ser null.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnType {
    Void,
    Primitive,
    Reference,
}

// Qué devuelve un método: nada (void o un constructor), siempre la misma constante, o cosas que
// varían o no se pueden leer sin compilar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Returns {
    Nothing,
    Always(String),
    Varied,
}

pub fn return_type(declaration: Node<'_>) -> ReturnType {
    match declaration
        .child_by_field_name(TYPE_FIELD)
        .map(|written| written.kind())
    {
        None | Some(VOID) => ReturnType::Void,
        Some(kind) if PRIMITIVE_TYPES.contains(&kind) => ReturnType::Primitive,
        Some(_) => ReturnType::Reference,
    }
}

// Los `return` del método, sin entrar en lambdas ni en clases anónimas o locales.
pub fn returned(method: Node<'_>, source: &[u8]) -> Returns {
    if method
        .child_by_field_name(TYPE_FIELD)
        .is_none_or(|written| written.kind() == VOID)
    {
        return Returns::Nothing;
    }
    let Some(body) = method.child_by_field_name(BODY_FIELD) else {
        return Returns::Varied;
    };
    let mut values = Vec::new();
    let mut pending = vec![body];
    while let Some(node) = pending.pop() {
        if node.kind() == RETURN {
            values.push(
                named_children(node)
                    .into_iter()
                    .find(|child| !COMMENTS.contains(&child.kind()))
                    .and_then(|value| literal_value(value, source)),
            );
        } else if !RETURN_BOUNDARIES.contains(&node.kind()) {
            pending.extend(named_children(node));
        }
    }
    let mut all = values.into_iter();
    match all.next() {
        Some(Some(first)) if all.all(|value| value.as_deref() == Some(first.as_str())) => {
            Returns::Always(first)
        }
        _ => Returns::Varied,
    }
}

// El campo que devuelve un getter simple, cuyo cuerpo es sólo `return campo;` o `return this.campo;`:
// IntelliJ lee la llamada como el campo.
pub fn returned_field(declaration: Node<'_>, source: &[u8]) -> Option<String> {
    let value = single_returned_value(declaration)?;
    let field = match value.kind() {
        IDENTIFIER => value,
        FIELD_ACCESS
            if value
                .child_by_field_name(OBJECT_FIELD)
                .is_some_and(|object| object.kind() == THIS) =>
        {
            value.child_by_field_name(FIELD_FIELD)?
        }
        _ => return None,
    };
    Some(text(field, source).to_owned())
}

// El parámetro de un cuerpo que es sólo `return p == null ? p : valor;` (o `? null :`, o la
// condición al revés): IntelliJ le infiere `null -> null`, y con un argumento no nulo un método
// `@Nullable` así no devuelve null (`Util.intern(s.substring(1))`).
pub fn null_forwarded_parameter(declaration: Node<'_>, source: &[u8]) -> Option<String> {
    let value = single_returned_value(declaration)?;
    if value.kind() != TERNARY {
        return None;
    }
    let condition = value.child_by_field_name(CONDITION_FIELD)?;
    let operator = text(condition.child_by_field_name(OPERATOR_FIELD)?, source);
    let compared = [LEFT_FIELD, RIGHT_FIELD]
        .iter()
        .filter_map(|field| condition.child_by_field_name(field))
        .collect::<Vec<_>>();
    let [left, right] = compared.as_slice() else {
        return None;
    };
    let checked = match (left.kind(), right.kind()) {
        (IDENTIFIER, NULL) => *left,
        (NULL, IDENTIFIER) => *right,
        _ => return None,
    };
    let when_null = match operator {
        EQUALS => value.child_by_field_name(CONSEQUENCE_FIELD)?,
        NOT_EQUALS => value.child_by_field_name(ALTERNATIVE_FIELD)?,
        _ => return None,
    };
    let parameter = text(checked, source);
    let forwards =
        when_null.kind() == NULL || (when_null.kind() == IDENTIFIER && text(when_null, source) == parameter);
    forwards.then(|| parameter.to_owned())
}

fn single_returned_value(declaration: Node<'_>) -> Option<Node<'_>> {
    let body = declaration.child_by_field_name(BODY_FIELD)?;
    let mut statements = named_children(body)
        .into_iter()
        .filter(|statement| !COMMENTS.contains(&statement.kind()));
    let (Some(statement), None) = (statements.next(), statements.next()) else {
        return None;
    };
    if statement.kind() != RETURN {
        return None;
    }
    named_children(statement)
        .into_iter()
        .find(|child| !COMMENTS.contains(&child.kind()))
}

// Si IntelliJ infiere puro el método (aproximado por el cuerpo): su resultado se recuerda como el de
// un getter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purity {
    Pure,
    Impure,
}

pub fn purity_of(method: Option<Node<'_>>) -> Purity {
    if method.is_some_and(has_pure_body) {
        Purity::Pure
    } else {
        Purity::Impure
    }
}

// Un cuerpo puro, aproximado: sólo llama métodos propios (sin receptor o sobre `this`), no crea
// objetos ni asigna.
fn has_pure_body(declaration: Node<'_>) -> bool {
    let Some(body) = declaration.child_by_field_name(BODY_FIELD) else {
        return false;
    };
    descendants(body).into_iter().all(|node| match node.kind() {
        PURE_INVOCATION => node
            .child_by_field_name(OBJECT_FIELD)
            .is_none_or(|object| object.kind() == THIS),
        kind => !IMPURE_KINDS.contains(&kind),
    })
}
