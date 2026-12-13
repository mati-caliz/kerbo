use super::members::{Declaration, DeclarationKind, declarator_dims, declare_one};
use super::modifiers::Direction;
use super::modifiers::{vertical_annotations, visit_annotations, visit_modifiers};
use super::statements::visit_statements;
use super::types::{add_dims, type_parameters_rest};
use super::types::{annotation_groups, extract_dims, is_annotation};
use super::{MINUS_FOUR, PLUS_FOUR, PLUS_TWO, Visited, Visitor, ZERO, child_of_kind, named_children};
use crate::formatter::java::doc::{BreakOp, BreakTag, FillMode, Indent, new_tag};
use crate::formatter::java::ops::TokenOptions;
use crate::formatter::java::output::BlankLineWanted;
use tree_sitter::Node;

// `visitMethod`: modificadores, parámetros de tipo, tipo de retorno y nombre, con cortes
// posibles antes del tipo y antes del nombre; los parámetros, `throws` y el cuerpo.
// Lo que va delante del nombre de un método: anotaciones de tipo, tipo de retorno y sus `[]`.
struct MethodHead<'tree> {
    type_annotations: Vec<Node<'tree>>,
    return_type_annotations: Vec<Node<'tree>>,
    base_return_type: Option<Node<'tree>>,
    dims: Vec<Vec<Node<'tree>>>,
}

// Los cortes antes del tipo de retorno y antes del nombre, de los que depende la sangría del resto.
struct MethodTags {
    before_name: BreakTag,
    before_type: BreakTag,
}

fn method_head<'tree>(
    v: &mut Visitor<'tree>,
    node: Node<'tree>,
) -> Result<MethodHead<'tree>, super::Failure> {
    let modifiers = child_of_kind(node, "modifiers");
    let has_type_parameters = node.child_by_field_name("type_parameters").is_some();
    let annotations_after_type_parameters: Vec<Node<'tree>> = named_children(node)
        .into_iter()
        .filter(|child| is_annotation(*child))
        .collect();
    let mut type_annotations = visit_modifiers(v, modifiers, Direction::Vertical, None)?;
    let return_type = node.child_by_field_name("type");
    let return_type_annotations = if !has_type_parameters && return_type.is_some() {
        std::mem::take(&mut type_annotations)
    } else {
        annotations_after_type_parameters
    };
    let (base_return_type, mut dims) = return_type.map_or((None, Vec::new()), |return_type| {
        let (base, dims) = extract_dims(return_type);
        (Some(base), dims)
    });
    if let Some(method_dims) = node.child_by_field_name("dimensions") {
        dims.extend(annotation_groups(method_dims));
    }
    if base_return_type.is_none() {
        vertical_annotations(v, &type_annotations)?;
        type_annotations.clear();
    }
    Ok(MethodHead {
        type_annotations,
        return_type_annotations,
        base_return_type,
        dims,
    })
}

fn independent_break(tag: &BreakTag) -> BreakOp {
    BreakOp::filled(FillMode::Independent, " ").with_tag(Some(BreakTag::clone(tag)))
}

fn method_return_type<'tree>(
    v: &mut Visitor<'tree>,
    head: &mut MethodHead<'tree>,
    base_return_type: Node<'tree>,
) -> Visited {
    v.builder.open(ZERO);
    if !head.return_type_annotations.is_empty() {
        visit_annotations(v, &head.return_type_annotations, false)?;
        v.builder.break_op(" ", Indent::ZERO);
    }
    v.scan(base_return_type)?;
    add_dims(v, &mut head.dims)?;
    v.builder.close();
    Ok(())
}

// Hasta el `(`: anotaciones de tipo, `<T>`, el tipo de retorno y el nombre.
fn method_name_and_type<'tree>(
    v: &mut Visitor<'tree>,
    node: Node<'tree>,
    head: &mut MethodHead<'tree>,
    tags: &MethodTags,
) -> Visited {
    v.builder.open(ZERO);
    let mut after_first_token = !head.type_annotations.is_empty();
    if after_first_token {
        visit_annotations(v, &head.type_annotations, false)?;
    }
    if let Some(type_parameters) = node.child_by_field_name("type_parameters") {
        if after_first_token {
            v.builder.break_to_fill(" ");
        }
        v.token("<")?;
        type_parameters_rest(v, type_parameters, PLUS_FOUR)?;
        after_first_token = true;
    }
    if let Some(base_return_type) = head.base_return_type {
        if after_first_token {
            v.builder.add_break(independent_break(&tags.before_type));
        }
        after_first_token = true;
        v.builder
            .open(Indent::conditional(&tags.before_type, PLUS_FOUR, ZERO));
        method_return_type(v, head, base_return_type)?;
    }
    if after_first_token {
        v.builder.add_break(independent_break(&tags.before_name));
    }
    if head.base_return_type.is_none() {
        v.builder.open(ZERO);
    }
    let name = node
        .child_by_field_name("name")
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.token(v.text(name))?;
    if !is_compact_constructor(node) {
        v.token("(")?;
    }
    v.builder.close();
    v.builder.close();
    Ok(())
}

// Desde los parámetros: `(a, b)`, los `[]` de después y `throws`.
fn method_parameters_and_throws<'tree>(
    v: &mut Visitor<'tree>,
    node: Node<'tree>,
    head: &mut MethodHead<'tree>,
) -> Visited {
    let parameters: Vec<Node<'tree>> = node
        .child_by_field_name("parameters")
        .map(named_children)
        .unwrap_or_default();
    if parameters
        .iter()
        .any(|parameter| parameter.kind() == "receiver_parameter")
    {
        return Err(Visitor::unsupported(node));
    }
    if !is_compact_constructor(node) {
        if !parameters.is_empty() {
            v.builder.break_to_fill("");
            visit_formals(v, &parameters)?;
        }
        v.token(")")?;
    }
    add_dims(v, &mut head.dims)?;
    if let Some(throws) = child_of_kind(node, "throws") {
        v.builder.break_to_fill(" ");
        v.builder.open(PLUS_FOUR);
        visit_throws_clause(v, throws)?;
        v.builder.close();
    }
    if let Some(default_value) = node.child_by_field_name("value") {
        visit_default_value(v, default_value)?;
    }
    Ok(())
}

fn is_compact_constructor(node: Node<'_>) -> bool {
    node.kind() == "compact_constructor_declaration"
}

// El `default` de un elemento de anotación: un `{...}` va pegado, lo demás puede cortar antes.
fn visit_default_value<'tree>(v: &mut Visitor<'tree>, value: Node<'tree>) -> Visited {
    v.builder.space();
    v.token("default")?;
    let is_array = matches!(
        value.kind(),
        "element_value_array_initializer" | "array_initializer"
    );
    v.builder.open(if is_array { MINUS_FOUR } else { ZERO });
    if is_array {
        v.builder.space();
    } else {
        v.builder.break_to_fill(" ");
    }
    v.scan(value)?;
    v.builder.close();
    Ok(())
}

// `visitMethod`: modificadores, parámetros de tipo, tipo de retorno y nombre, con cortes
// posibles antes del tipo y antes del nombre; los parámetros, `throws` y el cuerpo.
pub fn visit_method<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.record_markdown_javadoc(node);
    v.sync(node)?;
    let mut head = method_head(v, node)?;
    let tags = MethodTags {
        before_name: new_tag(),
        before_type: new_tag(),
    };
    v.builder.open(PLUS_FOUR);
    method_name_and_type(v, node, &mut head, &tags)?;
    v.builder
        .open(Indent::conditional(&tags.before_name, PLUS_FOUR, ZERO));
    v.builder
        .open(Indent::conditional(&tags.before_type, PLUS_FOUR, ZERO));
    v.builder.open(ZERO);
    method_parameters_and_throws(v, node, &mut head)?;
    v.builder.close();
    v.builder.close();
    v.builder.close();
    let body = node.child_by_field_name("body");
    if body.is_some() {
        v.builder.space();
        v.builder.token_with(
            "{",
            TokenOptions {
                plus_indent_comments_before: PLUS_TWO,
                break_and_indent_trailing_comment: Some(PLUS_TWO),
            },
        )?;
    } else {
        v.token(";")?;
    }
    v.builder.close();
    if let Some(body) = body {
        method_body(v, body)?;
    }
    Ok(())
}

pub fn method_body<'tree>(v: &mut Visitor<'tree>, body: Node<'tree>) -> Visited {
    let statements = named_children(body);
    if statements.is_empty() {
        v.blank_line_wanted(BlankLineWanted::No);
    } else {
        v.builder.open(PLUS_TWO);
        v.builder.forced_break();
        v.blank_line_wanted(BlankLineWanted::Preserve);
        visit_statements(v, &statements)?;
        v.builder.close();
        v.builder.forced_break();
        v.blank_line_wanted(BlankLineWanted::No);
        v.mark_for_partial_format();
    }
    v.token_indented("}", PLUS_TWO)
}

// `visitFormals`: los parámetros, separados por cortes que van todos juntos.
pub fn visit_formals<'tree>(v: &mut Visitor<'tree>, parameters: &[Node<'tree>]) -> Visited {
    if parameters.is_empty() {
        return Ok(());
    }
    v.builder.open(ZERO);
    for (position, parameter) in parameters.iter().enumerate() {
        if position > 0 {
            v.builder.break_op(" ", Indent::ZERO);
        }
        let trailing = (position.saturating_add(1) < parameters.len()).then_some(",");
        visit_parameter(v, *parameter, trailing)?;
    }
    v.builder.close();
    Ok(())
}

pub fn visit_throws_clause<'tree>(v: &mut Visitor<'tree>, throws: Node<'tree>) -> Visited {
    v.token("throws")?;
    v.builder.break_to_fill(" ");
    for (position, thrown) in named_children(throws).iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.break_op(" ", Indent::ZERO);
        }
        v.scan(*thrown)?;
    }
    Ok(())
}

pub fn visit_parameter<'tree>(
    v: &mut Visitor<'tree>,
    parameter: Node<'tree>,
    trailing: Option<&'static str>,
) -> Visited {
    v.sync(parameter)?;
    let modifiers = child_of_kind(parameter, "modifiers");
    if parameter.kind() == "spread_parameter" {
        let children = named_children(parameter);
        let type_node = children
            .iter()
            .copied()
            .find(|child| {
                !is_annotation(*child) && child.kind() != "modifiers" && child.kind() != "variable_declarator"
            })
            .ok_or_else(|| Visitor::unsupported(parameter))?;
        let declarator =
            child_of_kind(parameter, "variable_declarator").ok_or_else(|| Visitor::unsupported(parameter))?;
        let (base, mut dims) = extract_dims(type_node);
        let spread_annotations: Vec<Node<'tree>> = children
            .iter()
            .copied()
            .filter(|child| is_annotation(*child))
            .collect();
        if !spread_annotations.is_empty() {
            dims.push(spread_annotations);
        }
        dims.extend(declarator_dims(declarator));
        return declare_one(
            v,
            Declaration {
                kind: DeclarationKind::Parameter,
                direction: Direction::Horizontal,
                modifiers,
                type_node: Some(base),
                name: declarator
                    .child_by_field_name("name")
                    .filter(|name| name.kind() == "identifier"),
                dims,
                initializer: None,
                equals: "=",
                trailing,
            },
        );
    }
    if parameter.kind() != "formal_parameter" {
        return Err(Visitor::unsupported(parameter));
    }
    let type_node = parameter
        .child_by_field_name("type")
        .ok_or_else(|| Visitor::unsupported(parameter))?;
    let (base, mut dims) = extract_dims(type_node);
    dims.extend(declarator_dims(parameter));
    declare_one(
        v,
        Declaration {
            kind: DeclarationKind::Parameter,
            direction: Direction::Horizontal,
            modifiers,
            type_node: Some(base),
            name: parameter
                .child_by_field_name("name")
                .filter(|name| name.kind() == "identifier"),
            dims,
            initializer: None,
            equals: "=",
            trailing,
        },
    )
}
