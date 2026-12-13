use tree_sitter::Node;

use super::patterns::{visit_binding, visit_record_pattern};
use super::statements::{BlankLines, BlockOptions, skip_paren, visit_block, visit_statements};
use super::{PLUS_FOUR, PLUS_TWO, Visited, Visitor, ZERO, named_children};
use crate::formatter::java::doc::Indent;
use crate::formatter::java::output::BlankLineWanted;

const RULE_BLOCK: BlockOptions = BlockOptions {
    collapse_empty: true,
    leading: BlankLines::Remove,
    trailing: BlankLines::Remove,
};

// javac lee un `switch` en lugar de sentencia como `SwitchTree` y cualquier otro como
// `SwitchExpressionTree`; cambia cómo termina el cuerpo de un `case ... ->`.
fn is_statement(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        matches!(
            parent.kind(),
            "block"
                | "switch_block_statement_group"
                | "labeled_statement"
                | "if_statement"
                | "while_statement"
                | "do_statement"
                | "for_statement"
                | "enhanced_for_statement"
        )
    })
}

// `visitSwitch`: `switch (x) {`, los `case` y la llave de cierre.
pub fn visit_switch<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let condition = node
        .child_by_field_name("condition")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let body = node
        .child_by_field_name("body")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let in_statement = is_statement(node);
    v.token("switch")?;
    v.builder.space();
    v.token("(")?;
    v.scan(skip_paren(condition))?;
    v.token(")")?;
    v.builder.space();
    v.token_break_trailing_comment("{", PLUS_TWO)?;
    v.blank_line_wanted(BlankLineWanted::No);
    v.builder.open(PLUS_TWO);
    for (position, case) in named_children(body).iter().enumerate() {
        if position > 0 {
            v.blank_line_wanted(BlankLineWanted::Preserve);
        }
        if case.kind() == "switch_rule" {
            visit_rule(v, *case, in_statement)?;
        } else {
            visit_group(v, *case)?;
        }
    }
    v.builder.close();
    v.builder.forced_break();
    v.blank_line_wanted(BlankLineWanted::No);
    v.token_indented("}", PLUS_FOUR)
}

// El principio de `visitCase`: `default` o `case` con sus etiquetas, y la guarda `when`.
fn visit_label<'tree>(v: &mut Visitor<'tree>, label: Node<'tree>, indent: Indent) -> Visited {
    v.sync(label)?;
    v.mark_for_partial_format();
    v.builder.forced_break();
    v.builder.open(indent);
    if v.peek_is("default") {
        return v.token_indented("default", ZERO);
    }
    v.token_indented("case", ZERO)?;
    let children = named_children(label);
    let (guards, labels): (Vec<Node<'tree>>, Vec<Node<'tree>>) =
        children.into_iter().partition(|child| child.kind() == "guard");
    v.builder.open(ZERO);
    v.builder.space();
    for (position, each) in labels.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.break_op(" ", Indent::ZERO);
        }
        visit_case_label(v, *each)?;
    }
    v.builder.close();
    for guard in guards {
        let condition = named_children(guard)
            .first()
            .copied()
            .ok_or_else(|| Visitor::unsupported(guard))?;
        v.builder.break_to_fill(" ");
        v.token("when")?;
        v.builder.space();
        v.scan(condition)?;
    }
    Ok(())
}

fn visit_case_label<'tree>(v: &mut Visitor<'tree>, label: Node<'tree>) -> Visited {
    if label.kind() != "pattern" {
        return v.scan(label);
    }
    let inner = named_children(label)
        .first()
        .copied()
        .ok_or_else(|| Visitor::unsupported(label))?;
    match inner.kind() {
        "record_pattern" => visit_record_pattern(v, inner),
        "type_pattern" => {
            let children = named_children(inner);
            let [type_node, name] = children.as_slice() else {
                return Err(Visitor::unsupported(inner));
            };
            visit_binding(v, inner, *type_node, *name)
        }
        _ => Err(Visitor::unsupported(inner)),
    }
}

// Un grupo `case x:` con sus sentencias; tree-sitter puede juntar varias etiquetas en un grupo y
// javac las lee como `case` sin sentencias.
fn visit_group<'tree>(v: &mut Visitor<'tree>, group: Node<'tree>) -> Visited {
    let children = named_children(group);
    let labels: Vec<usize> = children
        .iter()
        .enumerate()
        .filter(|(_, child)| child.kind() == "switch_label")
        .map(|(position, _)| position)
        .collect();
    for (index, start) in labels.iter().enumerate() {
        let end = labels
            .get(index.saturating_add(1))
            .copied()
            .unwrap_or(children.len());
        let (Some(label), Some(statements)) =
            (children.get(*start), children.get(start.saturating_add(1)..end))
        else {
            return Err(Visitor::unsupported(group));
        };
        visit_label(v, *label, ZERO)?;
        v.token(":")?;
        v.builder.open(PLUS_TWO);
        visit_statements(v, statements)?;
        v.builder.close();
        v.builder.close();
    }
    Ok(())
}

// `case x -> cuerpo`: un bloque, un `throw` o una expresión.
fn visit_rule<'tree>(v: &mut Visitor<'tree>, rule: Node<'tree>, in_statement: bool) -> Visited {
    let children = named_children(rule);
    let (Some(label), Some(body)) = (children.first().copied(), children.last().copied()) else {
        return Err(Visitor::unsupported(rule));
    };
    visit_label(v, label, PLUS_FOUR)?;
    v.builder.space();
    v.token("-")?;
    v.token(">")?;
    if body.kind() == "block" {
        v.builder.close();
        v.builder.space();
        visit_block(v, body, RULE_BLOCK)?;
    } else {
        v.builder.break_op(" ", Indent::ZERO);
        let expression = named_children(body).first().copied();
        match expression {
            Some(expression) if body.kind() == "expression_statement" && !in_statement => {
                v.sync(body)?;
                v.scan(expression)?;
            }
            _ => v.scan(body)?,
        }
        v.builder.close();
    }
    v.builder.guess_token(";")?;
    Ok(())
}

// `visitYield`: `yield valor;`.
pub fn visit_yield<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let value = named_children(node)
        .first()
        .copied()
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.token("yield")?;
    v.builder.space();
    v.scan(value)?;
    v.token(";")
}
