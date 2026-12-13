use tree_sitter::Node;

use super::members::{Declaration, DeclarationKind, declare_one};
use super::modifiers::Direction;
use super::types::extract_dims;
use super::{PLUS_FOUR, Visited, Visitor, ZERO, named_children};
use crate::formatter::java::doc::Indent;

// `visitInstanceOf`: la expresión, un corte, `instanceof`, otro corte y el tipo o el patrón.
pub fn visit_instanceof<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let left = node
        .child_by_field_name("left")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let target = node
        .child_by_field_name("right")
        .or_else(|| node.child_by_field_name("pattern"))
        .ok_or_else(|| Visitor::unsupported(node))?;
    let binding = node.child_by_field_name("name");
    v.builder.open(PLUS_FOUR);
    v.scan(left)?;
    v.builder.break_op(" ", Indent::ZERO);
    v.builder.open(ZERO);
    v.token("instanceof")?;
    v.builder.break_op(" ", Indent::ZERO);
    match binding {
        Some(name) => visit_binding(v, node, target, name)?,
        None => v.scan(target)?,
    }
    v.builder.close();
    v.builder.close();
    Ok(())
}

fn has_final(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    node.children(&mut cursor).any(|child| child.kind() == "final")
}

// `visitBindingPattern`: el tipo y el nombre, declarados como un parámetro.
pub fn visit_binding<'tree>(
    v: &mut Visitor<'tree>,
    owner: Node<'tree>,
    type_node: Node<'tree>,
    name: Node<'tree>,
) -> Visited {
    if has_final(owner) || type_node.kind() == "annotated_type" {
        return Err(Visitor::unsupported(owner));
    }
    v.sync(type_node)?;
    let (base, dims) = extract_dims(type_node);
    declare_one(
        v,
        Declaration {
            kind: DeclarationKind::Parameter,
            direction: Direction::Horizontal,
            modifiers: None,
            type_node: Some(base),
            name: Some(name),
            dims,
            initializer: None,
            equals: "",
            trailing: None,
        },
    )
}

// `visitDeconstructionPattern`: `Point(int x, var y)`, con los componentes llenando.
pub fn visit_record_pattern<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let children = named_children(node);
    let (Some(deconstructor), Some(body)) = (children.first().copied(), children.last().copied()) else {
        return Err(Visitor::unsupported(node));
    };
    v.scan(deconstructor)?;
    v.builder.open(PLUS_FOUR);
    v.token("(")?;
    v.builder.break_op("", Indent::ZERO);
    for (position, component) in named_children(body).iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.break_op(" ", Indent::ZERO);
        }
        visit_component(v, *component)?;
    }
    v.builder.close();
    v.token(")")
}

fn visit_component<'tree>(v: &mut Visitor<'tree>, component: Node<'tree>) -> Visited {
    if component.kind() == "record_pattern" {
        return visit_record_pattern(v, component);
    }
    let children = named_children(component);
    match children.as_slice() {
        [nested] if nested.kind() == "record_pattern" => visit_record_pattern(v, *nested),
        [type_node, name] if name.kind() == "identifier" => visit_binding(v, component, *type_node, *name),
        _ => Err(Visitor::unsupported(component)),
    }
}
