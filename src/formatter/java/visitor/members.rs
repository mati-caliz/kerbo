use super::modifiers::{is_type_annotation, visit_annotations, visit_modifiers};
use super::types::add_dims;
use tree_sitter::Node;

use super::modifiers::Direction;
use super::types::{annotation_groups, extract_dims, has_arguments, is_annotation};
use super::{MINUS_FOUR, PLUS_FOUR, Visited, Visitor, ZERO, child_of_kind, named_children};
use crate::formatter::java::doc::{BreakOp, BreakTag, FillMode, Indent, new_tag};
use crate::formatter::java::output::BlankLineWanted;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclarationKind {
    None,
    Field,
    Parameter,
}

// Lo que `declareOne` necesita de una declaración: un campo, una variable local o un parámetro.
pub struct Declaration<'tree> {
    pub kind: DeclarationKind,
    pub direction: Direction,
    pub modifiers: Option<Node<'tree>>,
    pub type_node: Option<Node<'tree>>,
    pub name: Option<Node<'tree>>,
    pub dims: Vec<Vec<Node<'tree>>>,
    pub initializer: Option<Node<'tree>>,
    pub equals: &'static str,
    pub trailing: Option<&'static str>,
}

// Un parámetro con tipo (de lambda, de catch o de método): su nombre y sus dimensiones, sin inicializador.
pub fn formal_parameter<'tree>(
    parameter: Node<'tree>,
    modifiers: Option<Node<'tree>>,
    (base, dims): (Node<'tree>, Vec<Vec<Node<'tree>>>),
    trailing: Option<&'static str>,
) -> Declaration<'tree> {
    Declaration {
        kind: DeclarationKind::None,
        direction: field_annotation_direction(modifiers),
        modifiers,
        type_node: Some(base),
        name: parameter
            .child_by_field_name("name")
            .filter(|name| name.kind() == "identifier"),
        dims,
        initializer: None,
        equals: "=",
        trailing,
    }
}

fn is_array_initializer(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "array_initializer" | "element_value_array_initializer"
    )
}

// `fieldAnnotationDirection`: si alguna anotación tiene argumentos, van una por línea.
pub fn field_annotation_direction(modifiers: Option<Node<'_>>) -> Direction {
    let has_arguments = modifiers.is_some_and(|modifiers| {
        named_children(modifiers)
            .iter()
            .any(|child| has_arguments(*child))
    });
    if has_arguments {
        Direction::Vertical
    } else {
        Direction::Horizontal
    }
}

// `canLocalHaveHorizontalAnnotations`: en fila sólo si hay a lo sumo una y sin argumentos.
pub fn local_annotation_direction(modifiers: Option<Node<'_>>) -> Direction {
    let annotations: Vec<Node<'_>> = modifiers
        .map(named_children)
        .unwrap_or_default()
        .into_iter()
        .filter(|child| is_annotation(*child))
        .collect();
    let parameterless = annotations
        .iter()
        .filter(|annotation| !has_arguments(**annotation))
        .count();
    if parameterless <= 1 && parameterless == annotations.len() {
        Direction::Horizontal
    } else {
        Direction::Vertical
    }
}

pub fn declarator_dims(declarator: Node<'_>) -> Vec<Vec<Node<'_>>> {
    declarator
        .child_by_field_name("dimensions")
        .map(annotation_groups)
        .unwrap_or_default()
}

pub fn variable_name<'tree>(v: &mut Visitor<'tree>, name: Option<Node<'tree>>) -> Visited {
    match name {
        Some(name) => v.token(v.text(name)),
        None => v.token("_"),
    }
}

// `declareOne`: modificadores, tipo, nombre, `[]` y el inicializador, con un corte posible
// entre el tipo y el nombre y otro después del `=`.
pub fn declare_one<'tree>(v: &mut Visitor<'tree>, declaration: Declaration<'tree>) -> Visited {
    let type_break = new_tag();
    let vertical_annotation_break = new_tag();
    let is_field = declaration.kind == DeclarationKind::Field;
    if is_field {
        v.blank_line_wanted(BlankLineWanted::Conditional(vec![BreakTag::clone(
            &vertical_annotation_break,
        )]));
    }
    let mut dims = declaration.dims;
    let has_declaration_annotation = declaration.modifiers.is_some_and(|modifiers| {
        named_children(modifiers)
            .iter()
            .any(|child| is_annotation(*child) && !is_type_annotation(v, *child))
    });
    let parameter_indent = if declaration.kind == DeclarationKind::Parameter && has_declaration_annotation {
        PLUS_FOUR
    } else {
        ZERO
    };
    v.builder.open(parameter_indent);
    let annotations = visit_modifiers(
        v,
        declaration.modifiers,
        declaration.direction,
        Some(&vertical_annotation_break),
    )?;
    let has_type = declaration.type_node.is_some();
    v.builder.open(if has_type { PLUS_FOUR } else { ZERO });
    v.builder.open(ZERO);
    v.builder.open(ZERO);
    visit_annotations(v, &annotations, true)?;
    if let Some(type_node) = declaration.type_node {
        v.scan(type_node)?;
        v.builder.open(PLUS_FOUR);
        add_dims(v, &mut dims)?;
        v.builder.close();
    }
    v.builder.close();
    if has_type {
        v.builder.add_break(
            BreakOp::filled(FillMode::Independent, " ").with_tag(Some(BreakTag::clone(&type_break))),
        );
    }
    v.builder.open(Indent::conditional(&type_break, PLUS_FOUR, ZERO));
    variable_name(v, declaration.name)?;
    add_dims(v, &mut dims)?;
    v.builder.close();
    v.builder.close();
    if let Some(initializer) = declaration.initializer {
        v.builder.space();
        v.token(declaration.equals)?;
        if is_array_initializer(initializer) {
            v.builder.open(MINUS_FOUR);
            v.builder.space();
        } else {
            v.builder.open(Indent::conditional(&type_break, PLUS_FOUR, ZERO));
            v.builder.break_to_fill(" ");
        }
        v.scan(initializer)?;
        v.builder.close();
    }
    if let Some(trailing) = declaration.trailing
        && v.peek_is(trailing)
    {
        v.builder.guess_token(trailing)?;
    }
    v.builder.close();
    v.builder.close();
    if is_field {
        v.blank_line_wanted(BlankLineWanted::Conditional(vec![vertical_annotation_break]));
    }
    Ok(())
}

// `visitVariables`: un campo o una variable local; con varios declaradores, `declareMany`.
pub fn visit_variables<'tree>(
    v: &mut Visitor<'tree>,
    node: Node<'tree>,
    kind: DeclarationKind,
    direction: Direction,
) -> Visited {
    v.sync(node)?;
    let modifiers = child_of_kind(node, "modifiers");
    let type_node = node
        .child_by_field_name("type")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let mut cursor = node.walk();
    let declarators: Vec<Node<'tree>> = node.children_by_field_name("declarator", &mut cursor).collect();
    let [declarator] = declarators.as_slice() else {
        return declare_many(v, node, &declarators, direction);
    };
    if kind == DeclarationKind::Field {
        v.record_markdown_javadoc(node);
    }
    let (base, mut dims) = extract_dims(type_node);
    dims.extend(declarator_dims(*declarator));
    declare_one(
        v,
        Declaration {
            kind,
            direction,
            modifiers,
            type_node: Some(base),
            name: declarator
                .child_by_field_name("name")
                .filter(|name| name.kind() == "identifier"),
            dims,
            initializer: declarator.child_by_field_name("value"),
            equals: "=",
            trailing: Some(";"),
        },
    )
}

pub fn declare_many<'tree>(
    v: &mut Visitor<'tree>,
    node: Node<'tree>,
    declarators: &[Node<'tree>],
    direction: Direction,
) -> Visited {
    let modifiers = child_of_kind(node, "modifiers");
    let type_node = node
        .child_by_field_name("type")
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.builder.open(ZERO);
    let type_annotations = visit_modifiers(v, modifiers, direction, None)?;
    visit_annotations(v, &type_annotations, true)?;
    v.builder.open(PLUS_FOUR);
    v.builder.open(ZERO);
    let (base, mut dims) = extract_dims(type_node);
    v.scan(base)?;
    add_dims(v, &mut dims)?;
    for (position, declarator) in declarators.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
        }
        let mut fragment_dims = declarator_dims(*declarator);
        v.builder.break_op(" ", Indent::ZERO);
        v.builder.open(ZERO);
        add_dims(v, &mut fragment_dims)?;
        variable_name(
            v,
            declarator
                .child_by_field_name("name")
                .filter(|name| name.kind() == "identifier"),
        )?;
        add_dims(v, &mut fragment_dims)?;
        if let Some(initializer) = declarator.child_by_field_name("value") {
            v.builder.space();
            v.token("=")?;
            v.builder.open(PLUS_FOUR);
            v.builder.break_op(" ", Indent::ZERO);
            v.scan(initializer)?;
            v.builder.close();
        }
        v.builder.close();
        if position == 0 {
            v.builder.close();
        }
    }
    v.builder.close();
    v.token(";")?;
    v.builder.close();
    Ok(())
}
