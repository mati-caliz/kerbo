use super::members::declare_one;
use super::members::{Declaration, DeclarationKind, field_annotation_direction};
use super::statements::{BlankLines, BlockOptions, visit_block};
use super::types::extract_dims;
use super::{PLUS_FOUR, Visited, Visitor, ZERO, child_of_kind, named_children};
use tree_sitter::Node;

pub fn visit_try<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let body = node
        .child_by_field_name("body")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let children = named_children(node);
    let catches: Vec<Node<'tree>> = children
        .iter()
        .copied()
        .filter(|child| child.kind() == "catch_clause")
        .collect();
    let finally = children
        .iter()
        .copied()
        .find(|child| child.kind() == "finally_clause");
    v.builder.open(ZERO);
    v.token("try")?;
    v.builder.space();
    if let Some(resources) = node.child_by_field_name("resources") {
        visit_resources(v, resources)?;
    }
    let mut trailing_clauses = !catches.is_empty() || finally.is_some();
    visit_block(
        v,
        body,
        BlockOptions {
            collapse_empty: !trailing_clauses,
            leading: BlankLines::Preserve,
            trailing: BlankLines::preserved_if(trailing_clauses),
        },
    )?;
    for (position, catch_clause) in catches.iter().enumerate() {
        trailing_clauses = position.saturating_add(1) < catches.len() || finally.is_some();
        visit_catch_clause(v, *catch_clause, trailing_clauses)?;
    }
    if let Some(finally) = finally {
        let block = named_children(finally)
            .first()
            .copied()
            .ok_or_else(|| Visitor::unsupported(finally))?;
        v.builder.space();
        v.token("finally")?;
        v.builder.space();
        visit_block(
            v,
            block,
            BlockOptions {
                collapse_empty: false,
                leading: BlankLines::Preserve,
                trailing: BlankLines::Remove,
            },
        )?;
    }
    v.builder.close();
    Ok(())
}

pub fn visit_resources<'tree>(v: &mut Visitor<'tree>, resources: Node<'tree>) -> Visited {
    let items = named_children(resources);
    v.token("(")?;
    v.builder.open(if items.len() > 1 { PLUS_FOUR } else { ZERO });
    for (position, resource) in items.iter().enumerate() {
        if position > 0 {
            v.builder.forced_break();
        }
        if let Some(type_node) = resource.child_by_field_name("type") {
            let modifiers = child_of_kind(*resource, "modifiers");
            v.sync(*resource)?;
            let (base, dims) = extract_dims(type_node);
            declare_one(
                v,
                Declaration {
                    kind: DeclarationKind::Parameter,
                    direction: field_annotation_direction(modifiers),
                    modifiers,
                    type_node: Some(base),
                    name: resource
                        .child_by_field_name("name")
                        .filter(|name| name.kind() == "identifier"),
                    dims,
                    initializer: resource.child_by_field_name("value"),
                    equals: "=",
                    trailing: None,
                },
            )?;
        } else {
            let expression = named_children(*resource)
                .first()
                .copied()
                .ok_or_else(|| Visitor::unsupported(*resource))?;
            v.scan(expression)?;
        }
        if v.peek_is(";") {
            v.token(";")?;
            v.builder.space();
        }
    }
    if v.peek_is(";") {
        v.token(";")?;
        v.builder.space();
    }
    v.token(")")?;
    v.builder.close();
    v.builder.space();
    Ok(())
}

pub fn visit_catch_clause<'tree>(
    v: &mut Visitor<'tree>,
    node: Node<'tree>,
    allow_trailing_blank_line: bool,
) -> Visited {
    v.sync(node)?;
    let parameter =
        child_of_kind(node, "catch_formal_parameter").ok_or_else(|| Visitor::unsupported(node))?;
    let body = node
        .child_by_field_name("body")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let catch_type = child_of_kind(parameter, "catch_type").ok_or_else(|| Visitor::unsupported(parameter))?;
    let alternatives = named_children(catch_type);
    if alternatives.len() > 1 {
        return Err(Visitor::unsupported(catch_type));
    }
    let type_node = alternatives
        .first()
        .copied()
        .ok_or_else(|| Visitor::unsupported(catch_type))?;
    v.builder.space();
    v.token("catch")?;
    v.builder.space();
    v.token("(")?;
    v.builder.open(PLUS_FOUR);
    v.builder.break_to_fill("");
    v.builder.open(ZERO);
    let modifiers = child_of_kind(parameter, "modifiers");
    v.sync(parameter)?;
    let (base, dims) = extract_dims(type_node);
    declare_one(
        v,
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
            trailing: Some(";"),
        },
    )?;
    v.builder.close();
    v.builder.close();
    v.token(")")?;
    v.builder.space();
    visit_block(
        v,
        body,
        BlockOptions {
            collapse_empty: false,
            leading: BlankLines::Preserve,
            trailing: BlankLines::preserved_if(allow_trailing_blank_line),
        },
    )
}
