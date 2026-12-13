use tree_sitter::Node;

use super::modifiers::visit_annotations;
use super::types::{add_dims, extract_dims, is_annotation, visit_generic_type_annotated};
use super::{PLUS_FOUR, Visited, Visitor, named_children};

fn split_annotations(node: Node<'_>) -> (Vec<Node<'_>>, Option<Node<'_>>) {
    let (annotations, rest): (Vec<Node<'_>>, Vec<Node<'_>>) = named_children(node)
        .into_iter()
        .partition(|child| is_annotation(*child));
    (annotations, rest.last().copied())
}

// javac pega las anotaciones de un tipo al tipo más interno: el elemento de un arreglo o la base
// de un tipo genérico. `visitAnnotatedType` escribe las anotaciones, un corte que llena y el tipo.
pub fn visit_annotated_leaf<'tree>(
    v: &mut Visitor<'tree>,
    annotations: &[Node<'tree>],
    base: Node<'tree>,
) -> Visited {
    match base.kind() {
        "array_type" => {
            let (element, mut dims) = extract_dims(base);
            v.builder.open(PLUS_FOUR);
            visit_annotated_leaf(v, annotations, element)?;
            add_dims(v, &mut dims)?;
            v.builder.close();
            Ok(())
        }
        "generic_type" => visit_generic_type_annotated(v, base, annotations),
        "scoped_type_identifier" | "annotated_type" => Err(Visitor::unsupported(base)),
        _ => {
            visit_annotations(v, annotations, false)?;
            v.builder.break_to_fill(" ");
            v.scan(base)
        }
    }
}

// `@A String`, `@A List<T>` o `@A String[]` como argumento de tipo, en un `throws` o en un cast.
pub fn visit_annotated_type<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let (annotations, base) = split_annotations(node);
    let base = base.ok_or_else(|| Visitor::unsupported(node))?;
    visit_annotated_leaf(v, &annotations, base)
}

pub fn has_annotations(node: Node<'_>) -> bool {
    named_children(node).into_iter().any(is_annotation)
}

// `java.util.@A Map`: el calificador, el punto, las anotaciones y el nombre.
pub fn visit_annotated_select<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let children = named_children(node);
    let (Some(scope), Some(name)) = (children.first().copied(), children.last().copied()) else {
        return Err(Visitor::unsupported(node));
    };
    let annotations: Vec<Node<'tree>> = children
        .into_iter()
        .filter(|child| is_annotation(*child))
        .collect();
    v.scan(scope)?;
    v.token(".")?;
    visit_annotations(v, &annotations, false)?;
    v.builder.break_to_fill(" ");
    v.sync(name)?;
    v.token(v.text(name))
}
