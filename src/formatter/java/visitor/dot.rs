use super::arguments::add_arguments;
use super::dot_prefix::{dot_prefixes, visit_dot_with_prefix};
use super::types::add_type_arguments;

use tree_sitter::Node;

use super::{MINUS_FOUR, PLUS_FOUR, Visited, Visitor, ZERO, named_children};
use crate::formatter::java::doc::{BreakOp, BreakTag, FillMode, Indent, new_tag};
use crate::formatter::java::newlines::utf16_len;

const MIN_LENGTH: usize = 4;
const FILL_FIRST_ARGUMENT_MAX_NAME: usize = 4;

fn is_member_select(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "field_access" | "scoped_type_identifier" | "scoped_identifier" | "class_literal"
    )
}

fn is_identifier(node: Node<'_>) -> bool {
    matches!(node.kind(), "identifier" | "type_identifier" | "this" | "super")
}

pub fn array_base(node: Node<'_>) -> Node<'_> {
    let mut current = node;
    while current.kind() == "array_access" {
        match current.child_by_field_name("array") {
            Some(array) => current = array,
            None => break,
        }
    }
    current
}

// Los índices de `a[i][j]`, del de afuera al de adentro.
fn array_indices(node: Node<'_>) -> Vec<Node<'_>> {
    let mut indices = Vec::new();
    let mut current = node;
    while current.kind() == "array_access" {
        let (Some(array), Some(index)) = (
            current.child_by_field_name("array"),
            current.child_by_field_name("index"),
        ) else {
            break;
        };
        indices.push(index);
        current = array;
    }
    indices
}

// El objeto de un `a.b`: el de la izquierda del punto.
fn member_expression(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        "field_access" => node.child_by_field_name("object"),
        "scoped_identifier" => node.child_by_field_name("scope"),
        _ => named_children(node).first().copied(),
    }
}

fn member_name(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        "field_access" => node.child_by_field_name("field"),
        "scoped_identifier" => node.child_by_field_name("name"),
        _ => named_children(node).last().copied(),
    }
}

fn method_arguments(node: Node<'_>) -> Vec<Node<'_>> {
    node.child_by_field_name("arguments")
        .map(named_children)
        .unwrap_or_default()
}

// Una llamada: `a.m()` o la de un constructor calificado, `outer.super()`.
pub fn is_invocation(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "method_invocation" | "explicit_constructor_invocation"
    )
}

pub fn method_name<'tree>(v: &Visitor<'tree>, node: Node<'tree>) -> &'tree str {
    node.child_by_field_name("name")
        .or_else(|| node.child_by_field_name("constructor"))
        .map(|name| v.text(name))
        .unwrap_or_default()
}

pub fn member_name_text<'tree>(v: &Visitor<'tree>, node: Node<'tree>) -> Option<&'tree str> {
    if node.kind() == "class_literal" {
        return Some("class");
    }
    member_name(node)
        .filter(|name| is_identifier(*name))
        .map(|name| v.text(name))
}

// El `super` de `Interfaz.super.m()`: para javac es un eslabón más, `Interfaz.super`.
fn qualified_super(invocation: Node<'_>) -> Option<Node<'_>> {
    if invocation.kind() != "method_invocation" {
        return None;
    }
    let object = invocation.child_by_field_name("object");
    named_children(invocation)
        .into_iter()
        .find(|child| child.kind() == "super" && Some(*child) != object)
}

// El largo en el fuente de un eslabón; el de `Interfaz.super` empieza en la interfaz.
fn source_length(node: Node<'_>, source: &str) -> usize {
    let start = node
        .parent()
        .filter(|parent| node.kind() == "super" && qualified_super(*parent) == Some(node))
        .and_then(|parent| parent.child_by_field_name("object"))
        .map_or_else(|| node.start_byte(), |object| object.start_byte());
    utf16_len(source.get(start..node.end_byte()).unwrap_or_default())
}

pub fn simple_names<'tree>(v: &Visitor<'tree>, stack: &[Node<'tree>]) -> Vec<&'tree str> {
    let mut names = Vec::new();
    for item in stack {
        let is_array = item.kind() == "array_access";
        let expression = array_base(*item);
        if is_member_select(expression) {
            names.push(member_name_text(v, expression).unwrap_or_default());
        } else if is_identifier(expression) {
            names.push(v.text(expression));
        } else if is_invocation(expression) {
            names.push(method_name(v, expression));
            break;
        } else {
            break;
        }
        if is_array {
            break;
        }
    }
    names
}

// Los eslabones de la cadena, del primero al último, y la expresión de la base si no es un nombre.
fn dot_stack(node: Node<'_>) -> (Vec<Node<'_>>, Option<Node<'_>>) {
    let mut stack = Vec::new();
    let mut current = Some(node);
    while let Some(each) = current {
        stack.insert(0, each);
        let expression = array_base(each);
        if is_member_select(expression) {
            current = member_expression(expression);
        } else if is_invocation(expression) {
            current = expression.child_by_field_name("object");
            if let Some(qualified_super) = qualified_super(expression) {
                stack.insert(0, qualified_super);
            }
        } else if is_identifier(expression) {
            current = None;
        } else {
            let base = stack.remove(0);
            return (stack, Some(base));
        }
    }
    (stack, None)
}

// La base de la cadena (`new Foo()`, `(x)`, `a[0]`): devuelve si lo que sigue lleva punto.
fn dot_base<'tree>(
    v: &mut Visitor<'tree>,
    node: Node<'tree>,
    base: Node<'tree>,
) -> Result<bool, super::Failure> {
    let base_expression = array_base(base);
    if base_expression == node {
        return Err(Visitor::unsupported(node));
    }
    let has_class_body = base_expression.kind() == "object_creation_expression"
        && named_children(base_expression)
            .iter()
            .any(|child| child.kind() == "class_body");
    let need_dot = if has_class_body {
        v.builder.open(ZERO);
        v.scan(base_expression)?;
        v.token(".")?;
        false
    } else {
        v.builder.open(PLUS_FOUR);
        v.scan(base_expression)?;
        v.builder.break_op("", Indent::ZERO);
        true
    };
    format_array_indices(v, array_indices(base))?;
    Ok(need_dot)
}

// `visitDot`: una cadena `a.b(c).d[e].f()` se arma como una lista de eslabones; los primeros
// que son un tipo o un prefijo conocido van juntos.
pub fn visit_dot<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    let (stack, base) = dot_stack(node);
    let need_dot = match base {
        Some(base) => dot_base(v, node, base)?,
        None => false,
    };
    if base.is_some() && stack.is_empty() {
        v.builder.close();
        return Ok(());
    }
    let prefixes = dot_prefixes(v, &stack, base.is_some());
    if prefixes.positions.is_empty() {
        visit_regular_dot(v, &stack, need_dot)?;
    } else {
        visit_dot_with_prefix(v, &stack, need_dot, &prefixes)?;
    }
    if base.is_some() {
        v.builder.close();
    }
    Ok(())
}

pub fn visit_regular_dot<'tree>(v: &mut Visitor<'tree>, items: &[Node<'tree>], need_dot: bool) -> Visited {
    let trailing_dereferences = items.len() > 1;
    let need_dot0 = need_dot;
    let mut need_dot = need_dot;
    if !need_dot0 {
        v.builder.open(PLUS_FOUR);
    }
    let mut length = if need_dot0 { MIN_LENGTH } else { 0 };
    for item in items {
        if need_dot {
            if length > MIN_LENGTH {
                v.builder.break_op("", Indent::ZERO);
            }
            v.token(".")?;
            length = length.saturating_add(1);
        }
        let indent = if trailing_dereferences { ZERO } else { MINUS_FOUR };
        if !fill_first_argument(v, *item, items, indent)? {
            let type_arguments_tag = new_tag();
            dot_expression_up_to_args(v, *item, Some(&type_arguments_tag))?;
            let type_arguments_indent = Indent::conditional(&type_arguments_tag, PLUS_FOUR, ZERO);
            let arguments_indent = if trailing_dereferences || need_dot {
                PLUS_FOUR
            } else {
                ZERO
            };
            dot_expression_args_and_paren(v, *item, type_arguments_indent, arguments_indent)?;
        }
        length = length.saturating_add(source_length(*item, v.source));
        need_dot = true;
    }
    if !need_dot0 {
        v.builder.close();
    }
    Ok(())
}

pub fn fill_first_argument<'tree>(
    v: &mut Visitor<'tree>,
    item: Node<'tree>,
    items: &[Node<'tree>],
    indent: Indent,
) -> Result<bool, super::Failure> {
    if items.len() < 2 || !is_invocation(item) {
        return Ok(false);
    }
    let name = method_name(v, item);
    let arguments = method_arguments(item);
    let [argument] = arguments.as_slice() else {
        return Ok(false);
    };
    if item.child_by_field_name("object").is_some()
        || utf16_len(name) > FILL_FIRST_ARGUMENT_MAX_NAME
        || item.child_by_field_name("type_arguments").is_some()
    {
        return Ok(false);
    }
    v.builder.open(ZERO);
    v.builder.open(indent);
    v.token(name)?;
    v.token("(")?;
    v.scan(*argument)?;
    v.builder.close();
    v.token(")")?;
    v.builder.close();
    Ok(true)
}

pub fn dot_expression_up_to_args<'tree>(
    v: &mut Visitor<'tree>,
    item: Node<'tree>,
    type_arguments_tag: Option<&BreakTag>,
) -> Visited {
    let expression = array_base(item);
    if is_member_select(expression) {
        let name = member_name_text(v, expression).ok_or_else(|| Visitor::unsupported(expression))?;
        return v.token(name);
    }
    if is_invocation(expression) {
        let type_arguments = expression.child_by_field_name("type_arguments");
        if type_arguments.is_some() {
            v.builder.open(PLUS_FOUR);
            add_type_arguments(v, type_arguments, ZERO)?;
            v.builder
                .add_break(BreakOp::filled(FillMode::Unified, "").with_tag(type_arguments_tag.cloned()));
            v.builder.close();
        }
        return v.token(method_name(v, expression));
    }
    if is_identifier(expression) {
        return v.token(v.text(expression));
    }
    v.scan(expression)
}

pub fn dot_expression_args_and_paren<'tree>(
    v: &mut Visitor<'tree>,
    item: Node<'tree>,
    type_arguments_indent: Indent,
    indent: Indent,
) -> Visited {
    let indices = array_indices(item);
    let expression = array_base(item);
    if is_invocation(expression) {
        v.builder.open(type_arguments_indent);
        add_arguments(v, &method_arguments(expression), indent)?;
        v.builder.close();
    }
    format_array_indices(v, indices)
}

pub fn format_array_indices<'tree>(v: &mut Visitor<'tree>, indices: Vec<Node<'tree>>) -> Visited {
    if indices.is_empty() {
        return Ok(());
    }
    v.builder.open(ZERO);
    for index in indices.into_iter().rev() {
        v.token("[")?;
        v.builder.break_to_fill("");
        v.scan(index)?;
        v.token("]")?;
    }
    v.builder.close();
    Ok(())
}
