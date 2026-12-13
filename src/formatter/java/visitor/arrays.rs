use super::annotated_types::visit_annotated_leaf;
use super::arguments::{arguments_are_tabular, has_only_short_items};
use super::types::extract_dims;
use super::types::maybe_add_dims;
use super::{MINUS_TWO, PLUS_FOUR, PLUS_TWO, Visited, Visitor, ZERO, named_children};
use crate::formatter::java::doc::{BreakOp, FillMode};
use tree_sitter::Node;

// `visitNewArray`: `new int[n][]` y `{a, b}`, en fila, llenando o en tabla.
pub fn visit_array_creation<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let type_node = node
        .child_by_field_name("type")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let mut cursor = node.walk();
    let dimension_nodes: Vec<Node<'tree>> = node.children_by_field_name("dimensions", &mut cursor).collect();
    let mut expressions: Vec<Node<'tree>> = dimension_nodes
        .iter()
        .filter(|dimension| dimension.kind() == "dimensions_expr")
        .filter_map(|dimension| {
            named_children(*dimension)
                .into_iter()
                .find(|child| !super::types::is_annotation(*child))
        })
        .collect();
    let mut annotations: Vec<Vec<Node<'tree>>> = dimension_nodes
        .iter()
        .map(|dimension| {
            named_children(*dimension)
                .into_iter()
                .filter(|child| super::types::is_annotation(*child))
                .collect::<Vec<_>>()
        })
        .filter(|group| !group.is_empty())
        .collect();
    let value = node.child_by_field_name("value");
    v.builder.open(PLUS_FOUR);
    v.token("new")?;
    v.builder.space();
    let (base, extracted) = extract_dims(type_node);
    annotations.extend(extracted);
    let new_annotations: Vec<Node<'tree>> = named_children(node)
        .into_iter()
        .filter(|child| super::types::is_annotation(*child))
        .collect();
    if new_annotations.is_empty() {
        v.scan(base)?;
    } else {
        visit_annotated_leaf(v, &new_annotations, base)?;
    }
    v.builder.open(ZERO);
    maybe_add_dims(v, &mut expressions, &mut annotations)?;
    v.builder.close();
    v.builder.close();
    if let Some(value) = value {
        v.builder.space();
        visit_array_initializer(v, value)?;
    }
    Ok(())
}

pub fn visit_array_initializer<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let expressions = named_children(node);
    if expressions.is_empty() {
        v.token_break_trailing_comment("{", PLUS_TWO)?;
        if v.peek_is(",") {
            v.token(",")?;
        }
        return v.token_indented("}", PLUS_TWO);
    }
    if let Some(columns) = arguments_are_tabular(v, &expressions) {
        return visit_tabular_initializer(v, &expressions, columns);
    }
    let in_member_value_pair = node
        .parent()
        .is_some_and(|parent| matches!(parent.kind(), "annotation_argument_list" | "element_value_pair"));
    let short_items = has_only_short_items(v, &expressions);
    let allow_filled_elements_on_own_line = short_items || !in_member_value_pair;
    v.builder.open(PLUS_TWO);
    v.token_break_trailing_comment("{", PLUS_TWO)?;
    let has_trailing_comma = expressions
        .last()
        .and_then(|last| v.builder.input.token_at(last.end_byte()))
        .is_some_and(|token| v.builder.input.token_tok(token).text == ",");
    let fill = if has_trailing_comma {
        FillMode::Forced
    } else {
        FillMode::Unified
    };
    v.builder.add_break(BreakOp::filled(fill, ""));
    if allow_filled_elements_on_own_line {
        v.builder.open(ZERO);
    }
    let fill_mode = if short_items {
        FillMode::Independent
    } else {
        FillMode::Unified
    };
    for (position, expression) in expressions.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.add_break(BreakOp::filled(fill_mode, " "));
        }
        v.scan(*expression)?;
    }
    v.builder.guess_token(",")?;
    if allow_filled_elements_on_own_line {
        v.builder.close();
    }
    v.builder.break_op("", MINUS_TWO);
    v.builder.close();
    v.token_indented("}", PLUS_TWO)
}

pub fn visit_tabular_initializer<'tree>(
    v: &mut Visitor<'tree>,
    expressions: &[Node<'tree>],
    columns: usize,
) -> Visited {
    v.builder.open(PLUS_TWO);
    v.token("{")?;
    v.builder.forced_break();
    for (row_index, row) in expressions.chunks(columns.max(1)).enumerate() {
        if row_index > 0 {
            v.builder.forced_break();
        }
        let first_is_array = row
            .first()
            .is_some_and(|first| matches!(first.kind(), "array_initializer" | "array_creation_expression"));
        v.builder.open(if first_is_array || columns == 1 {
            ZERO
        } else {
            PLUS_FOUR
        });
        for (position, item) in row.iter().enumerate() {
            if position > 0 {
                v.token(",")?;
                v.builder.break_to_fill(" ");
            }
            v.scan(*item)?;
        }
        v.builder.guess_token(",")?;
        v.builder.close();
    }
    v.builder.break_op("", MINUS_TWO);
    v.builder.close();
    v.token_indented("}", PLUS_TWO)
}
