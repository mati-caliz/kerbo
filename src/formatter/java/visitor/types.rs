use super::annotated_types::visit_annotated_leaf;
use super::modifiers::visit_annotations;
use tree_sitter::Node;

use super::{PLUS_FOUR, Visited, Visitor, ZERO, named_children};
use crate::formatter::java::doc::Indent;

pub fn is_annotation(node: Node<'_>) -> bool {
    matches!(node.kind(), "annotation" | "marker_annotation")
}

pub fn annotations_among<'tree>(children: &[Node<'tree>]) -> Vec<Node<'tree>> {
    children
        .iter()
        .copied()
        .filter(|child| is_annotation(*child))
        .collect()
}

// Si la anotación tiene argumentos: `@A()` no tiene, como `@A`.
pub fn has_arguments(annotation: Node<'_>) -> bool {
    annotation
        .child_by_field_name("arguments")
        .is_some_and(|arguments| !named_children(arguments).is_empty())
}

// `DimensionHelpers.extractDims`: el tipo sin los `[]` y las anotaciones de cada par de corchetes,
// agrupadas como las consume `maybeAddDims`.
pub fn extract_dims(node: Node<'_>) -> (Node<'_>, Vec<Vec<Node<'_>>>) {
    if node.kind() != "array_type" {
        return (node, Vec::new());
    }
    let element = node.child_by_field_name("element").unwrap_or(node);
    let groups = node
        .child_by_field_name("dimensions")
        .map(annotation_groups)
        .unwrap_or_default();
    (element, groups)
}

pub fn annotation_groups(dimensions: Node<'_>) -> Vec<Vec<Node<'_>>> {
    let mut groups = Vec::new();
    let mut current = Vec::new();
    let mut cursor = dimensions.walk();
    for child in dimensions.children(&mut cursor) {
        if is_annotation(child) {
            current.push(child);
        } else if child.kind() == "[" && !current.is_empty() {
            groups.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

// `maybeAddDims`: los `[]`, `[expr]` y `...` que siguen en el fuente, con sus anotaciones.
pub fn maybe_add_dims<'tree>(
    v: &mut Visitor<'tree>,
    expressions: &mut Vec<Node<'tree>>,
    annotations: &mut Vec<Vec<Node<'tree>>>,
) -> Visited {
    let mut last_was_annotation = false;
    while let Some(next) = v.builder.peek_token(0) {
        match next {
            "@" => {
                if annotations.is_empty() {
                    return Ok(());
                }
                let group = annotations.remove(0);
                if group.is_empty() {
                    continue;
                }
                v.builder.break_to_fill(" ");
                visit_annotations(v, &group, false)?;
                last_was_annotation = true;
            }
            "[" => {
                add_bracket(v, expressions, last_was_annotation)?;
                last_was_annotation = false;
            }
            "." => {
                if v.builder.peek_token(1) != Some(".") || v.builder.peek_token(2) != Some(".") {
                    return Ok(());
                }
                v.builder
                    .break_to_fill(if last_was_annotation { " " } else { "" });
                v.builder.op("...")?;
                last_was_annotation = false;
            }
            _ => return Ok(()),
        }
    }
    Ok(())
}

pub fn add_dims<'tree>(v: &mut Visitor<'tree>, annotations: &mut Vec<Vec<Node<'tree>>>) -> Visited {
    maybe_add_dims(v, &mut Vec::new(), annotations)
}

pub fn visit_primitive_type<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    v.token(v.text(node))
}

// `visitParameterizedType`: `List<String>`, `Map<K, V>` o `Foo<>`.
pub fn visit_generic_type<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    visit_generic_type_annotated(v, node, &[])
}

fn visit_generic_base<'tree>(
    v: &mut Visitor<'tree>,
    base: Node<'tree>,
    annotations: &[Node<'tree>],
) -> Visited {
    if annotations.is_empty() {
        v.scan(base)
    } else {
        visit_annotated_leaf(v, annotations, base)
    }
}

// El tipo genérico con las anotaciones que javac le pega a su base (`@A List<T>`).
pub fn visit_generic_type_annotated<'tree>(
    v: &mut Visitor<'tree>,
    node: Node<'tree>,
    annotations: &[Node<'tree>],
) -> Visited {
    if annotations.is_empty() {
        v.sync(node)?;
    }
    let children = named_children(node);
    let (Some(base), Some(arguments)) = (children.first().copied(), children.get(1).copied()) else {
        return Err(Visitor::unsupported(node));
    };
    let type_arguments = named_children(arguments);
    if type_arguments.is_empty() {
        visit_generic_base(v, base, annotations)?;
        v.token("<")?;
        return v.token(">");
    }
    v.builder.open(PLUS_FOUR);
    visit_generic_base(v, base, annotations)?;
    v.token("<")?;
    v.builder.break_op("", Indent::ZERO);
    v.builder.open(ZERO);
    for (position, argument) in type_arguments.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.break_op(" ", Indent::ZERO);
        }
        v.scan(*argument)?;
    }
    v.builder.close();
    v.builder.close();
    v.token(">")
}

pub fn visit_wildcard<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let (annotations, rest): (Vec<Node<'tree>>, Vec<Node<'tree>>) = named_children(node)
        .into_iter()
        .partition(|child| is_annotation(*child));
    if !annotations.is_empty() {
        visit_annotations(v, &annotations, false)?;
        v.builder.break_to_fill(" ");
    }
    let bound = rest.into_iter().find(|child| child.kind() != "super");
    v.builder.open(ZERO);
    v.token("?")?;
    if let Some(bound) = bound {
        let keyword = if v.peek_is("extends") { "extends" } else { "super" };
        v.builder.open(PLUS_FOUR);
        v.builder.space();
        v.token(keyword)?;
        v.builder.break_op(" ", Indent::ZERO);
        v.scan(bound)?;
        v.builder.close();
    }
    v.builder.close();
    Ok(())
}

// `visitAnnotatedArrayType`: el tipo base y sus `[]`.
pub fn visit_array_type<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let (base, mut dims) = extract_dims(node);
    v.builder.open(PLUS_FOUR);
    v.scan(base)?;
    add_dims(v, &mut dims)?;
    v.builder.close();
    Ok(())
}

// `typeParametersRest`: lo que sigue a `<` en `class X<A, B extends C>`.
pub fn type_parameters_rest<'tree>(
    v: &mut Visitor<'tree>,
    type_parameters: Node<'tree>,
    plus_indent: Indent,
) -> Visited {
    v.builder.open(plus_indent);
    v.builder.break_op("", Indent::ZERO);
    v.builder.open(ZERO);
    for (position, parameter) in named_children(type_parameters).iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.break_op(" ", Indent::ZERO);
        }
        visit_type_parameter(v, *parameter)?;
    }
    v.token(">")?;
    v.builder.close();
    v.builder.close();
    Ok(())
}

pub fn visit_type_parameter<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let children = named_children(node);
    let annotations = annotations_among(&children);
    let name = children
        .iter()
        .copied()
        .find(|child| child.kind() == "type_identifier" || child.kind() == "identifier")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let bounds: Vec<Node<'tree>> = children
        .iter()
        .find(|child| child.kind() == "type_bound")
        .map(|bound| named_children(*bound))
        .unwrap_or_default();
    v.builder.open(ZERO);
    visit_annotations(v, &annotations, true)?;
    v.token(v.text(name))?;
    if !bounds.is_empty() {
        v.builder.space();
        v.token("extends")?;
        v.builder.open(PLUS_FOUR);
        v.builder.break_op(" ", Indent::ZERO);
        v.builder.open(PLUS_FOUR);
        for (position, bound) in bounds.iter().enumerate() {
            if position > 0 {
                v.builder.break_to_fill(" ");
                v.token("&")?;
                v.builder.space();
            }
            v.scan(*bound)?;
        }
        v.builder.close();
        v.builder.close();
    }
    v.builder.close();
    Ok(())
}

// `addTypeArguments`: `<A, B>` delante del nombre de un método o de un `new`.
pub fn add_type_arguments<'tree>(
    v: &mut Visitor<'tree>,
    type_arguments: Option<Node<'tree>>,
    plus_indent: Indent,
) -> Visited {
    let arguments = type_arguments.map(named_children).unwrap_or_default();
    if arguments.is_empty() {
        return Ok(());
    }
    v.token("<")?;
    v.builder.open(plus_indent);
    for (position, argument) in arguments.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.break_to_fill(" ");
        }
        v.scan(*argument)?;
    }
    v.builder.close();
    v.token(">")
}

fn add_bracket<'tree>(
    v: &mut Visitor<'tree>,
    expressions: &mut Vec<Node<'tree>>,
    after_annotation: bool,
) -> Visited {
    v.builder.break_to_fill(if after_annotation { " " } else { "" });
    v.token("[")?;
    if !v.peek_is("]") {
        if expressions.is_empty() {
            return Err(super::Failure::Mismatch(
                v.builder.current_position().unwrap_or_default(),
            ));
        }
        let expression = expressions.remove(0);
        v.scan(expression)?;
    }
    v.token("]")
}
