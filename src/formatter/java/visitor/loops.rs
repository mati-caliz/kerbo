use super::members::{Declaration, DeclarationKind};
use super::members::{declare_one, visit_variables};
use super::modifiers::Direction;
use super::statements::{BlankLines, BlockOptions, is_block, skip_paren, visit_statement};
use super::types::extract_dims;
use super::{PLUS_FOUR, Visited, Visitor, ZERO, child_of_kind};
use crate::formatter::java::doc::Indent;
use tree_sitter::Node;

const LOOP_BODY: BlockOptions = BlockOptions {
    collapse_empty: true,
    leading: BlankLines::Preserve,
    trailing: BlankLines::Remove,
};

fn synced_condition_and_body<'tree>(
    v: &mut Visitor<'tree>,
    node: Node<'tree>,
) -> Result<(Node<'tree>, Node<'tree>), super::Failure> {
    v.sync(node)?;
    let (Some(condition), Some(body)) = (
        node.child_by_field_name("condition"),
        node.child_by_field_name("body"),
    ) else {
        return Err(Visitor::unsupported(node));
    };
    Ok((condition, body))
}

pub fn visit_while<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    let (condition, body) = synced_condition_and_body(v, node)?;
    v.token("while")?;
    v.builder.space();
    v.token("(")?;
    v.scan(skip_paren(condition))?;
    v.token(")")?;
    visit_statement(v, body, LOOP_BODY)
}

pub fn visit_do<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    let (condition, body) = synced_condition_and_body(v, node)?;
    v.token("do")?;
    visit_statement(
        v,
        body,
        BlockOptions {
            collapse_empty: true,
            leading: BlankLines::Preserve,
            trailing: BlankLines::Preserve,
        },
    )?;
    if is_block(body) {
        v.builder.space();
    } else {
        v.builder.break_op(" ", Indent::ZERO);
    }
    v.token("while")?;
    v.builder.space();
    v.token("(")?;
    v.scan(skip_paren(condition))?;
    v.token(")")?;
    v.token(";")
}

pub fn visit_enhanced_for<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let (Some(type_node), Some(name), Some(value), Some(body)) = (
        node.child_by_field_name("type"),
        node.child_by_field_name("name"),
        node.child_by_field_name("value"),
        node.child_by_field_name("body"),
    ) else {
        return Err(Visitor::unsupported(node));
    };
    v.builder.open(ZERO);
    v.token("for")?;
    v.builder.space();
    v.token("(")?;
    v.builder.open(ZERO);
    let (base, mut dims) = extract_dims(type_node);
    if let Some(name_dims) = node.child_by_field_name("dimensions") {
        dims.extend(super::types::annotation_groups(name_dims));
    }
    declare_one(
        v,
        Declaration {
            kind: DeclarationKind::None,
            direction: Direction::Horizontal,
            modifiers: child_of_kind(node, "modifiers"),
            type_node: Some(base),
            name: Some(name).filter(|name| name.kind() == "identifier"),
            dims,
            initializer: Some(value),
            equals: ":",
            trailing: None,
        },
    )?;
    v.builder.close();
    v.token(")")?;
    v.builder.close();
    visit_statement(v, body, LOOP_BODY)
}

pub fn visit_for<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let mut init_cursor = node.walk();
    let initializers: Vec<Node<'tree>> = node.children_by_field_name("init", &mut init_cursor).collect();
    let mut update_cursor = node.walk();
    let updates: Vec<Node<'tree>> = node
        .children_by_field_name("update", &mut update_cursor)
        .collect();
    let condition = node.child_by_field_name("condition");
    let body = node
        .child_by_field_name("body")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let is_declaration = initializers
        .first()
        .is_some_and(|first| first.kind() == "local_variable_declaration");
    v.token("for")?;
    v.builder.space();
    v.token("(")?;
    v.builder.open(PLUS_FOUR);
    v.builder.open(if initializers.len() > 1 && !is_declaration {
        PLUS_FOUR
    } else {
        ZERO
    });
    if let Some(first) = initializers.first().filter(|_| is_declaration) {
        visit_variables(v, *first, DeclarationKind::None, Direction::Horizontal)?;
    } else if initializers.is_empty() {
        v.token(";")?;
    } else {
        v.builder.open(ZERO);
        for (position, initializer) in initializers.iter().enumerate() {
            if position > 0 {
                v.token(",")?;
                v.builder.break_op(" ", Indent::ZERO);
            }
            v.scan(*initializer)?;
        }
        v.token(";")?;
        v.builder.close();
    }
    v.builder.close();
    v.builder.break_op(" ", Indent::ZERO);
    if let Some(condition) = condition {
        v.scan(condition)?;
    }
    v.token(";")?;
    if updates.is_empty() {
        v.builder.space();
    } else {
        v.builder.break_op(" ", Indent::ZERO);
        v.builder.open(if updates.len() <= 1 { ZERO } else { PLUS_FOUR });
        for (position, update) in updates.iter().enumerate() {
            if position > 0 {
                v.token(",")?;
                v.builder.break_to_fill(" ");
            }
            v.scan(*update)?;
        }
        v.builder.guess_token(";")?;
        v.builder.close();
    }
    v.builder.close();
    v.token(")")?;
    visit_statement(v, body, LOOP_BODY)
}
