use super::members::visit_variables;
use tree_sitter::Node;

use super::members::{DeclarationKind, local_annotation_direction};
use super::{PLUS_FOUR, PLUS_TWO, Visited, Visitor, ZERO, child_of_kind, named_children};
use crate::formatter::java::doc::Indent;
use crate::formatter::java::output::BlankLineWanted;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockOptions {
    pub collapse_empty: bool,
    pub leading: BlankLines,
    pub trailing: BlankLines,
}

// Si se conservan las líneas en blanco al principio o al final de un bloque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlankLines {
    Preserve,
    Remove,
}

impl BlankLines {
    pub const fn preserved_if(preserve: bool) -> Self {
        if preserve { Self::Preserve } else { Self::Remove }
    }

    const fn wanted(self) -> BlankLineWanted {
        match self {
            Self::Preserve => BlankLineWanted::Preserve,
            Self::Remove => BlankLineWanted::No,
        }
    }
}

const PLAIN_BLOCK: BlockOptions = BlockOptions {
    collapse_empty: false,
    leading: BlankLines::Remove,
    trailing: BlankLines::Remove,
};

// El contenido de un paréntesis de `if (x)`, `while (x)` o `synchronized (x)`.
pub fn skip_paren(node: Node<'_>) -> Node<'_> {
    if node.kind() == "parenthesized_expression" {
        named_children(node).first().copied().unwrap_or(node)
    } else {
        node
    }
}

pub fn is_block(node: Node<'_>) -> bool {
    node.kind() == "block"
}

// `visitStatements`: una sentencia por línea, conservando las líneas en blanco entre ellas.
pub fn visit_statements<'tree>(v: &mut Visitor<'tree>, statements: &[Node<'tree>]) -> Visited {
    v.drop_empty_declarations()?;
    for (position, statement) in statements.iter().enumerate() {
        v.builder.forced_break();
        if position > 0 {
            v.blank_line_wanted(BlankLineWanted::Preserve);
        }
        v.mark_for_partial_format();
        if statement.kind() == "local_variable_declaration" {
            let direction = local_annotation_direction(child_of_kind(*statement, "modifiers"));
            visit_variables(v, *statement, DeclarationKind::None, direction)?;
        } else {
            v.scan(*statement)?;
        }
    }
    Ok(())
}

pub fn visit_block<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>, options: BlockOptions) -> Visited {
    v.sync(node)?;
    let statements = named_children(node);
    if options.collapse_empty && statements.is_empty() {
        if v.peek_is(";") {
            return v.token(";");
        }
        v.token_break_trailing_comment("{", PLUS_TWO)?;
        v.blank_line_wanted(BlankLineWanted::No);
        return v.token_indented("}", PLUS_TWO);
    }
    v.builder.open(ZERO);
    v.builder.open(PLUS_TWO);
    v.token_break_trailing_comment("{", PLUS_TWO)?;
    v.blank_line_wanted(options.leading.wanted());
    visit_statements(v, &statements)?;
    v.builder.close();
    v.builder.forced_break();
    v.builder.close();
    v.blank_line_wanted(options.trailing.wanted());
    v.mark_for_partial_format();
    v.token_indented("}", PLUS_TWO)
}

// `visitStatement`: el cuerpo de un `if`, `for` o `while`; si no es un bloque va en la línea
// siguiente, más adentro.
pub fn visit_statement<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>, options: BlockOptions) -> Visited {
    v.sync(node)?;
    if is_block(node) {
        v.builder.space();
        return visit_block(v, node, options);
    }
    v.builder.open(PLUS_TWO);
    v.builder.break_op(" ", Indent::ZERO);
    v.scan(node)?;
    v.builder.close();
    Ok(())
}

pub fn visit_expression_statement<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let expression = named_children(node)
        .first()
        .copied()
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.scan(expression)?;
    v.token(";")
}

pub fn visit_return<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    v.token("return")?;
    if let Some(expression) = named_children(node).first().copied() {
        v.builder.space();
        v.scan(expression)?;
    }
    v.token(";")
}

pub fn visit_throw<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    v.token("throw")?;
    v.builder.space();
    let expression = named_children(node)
        .first()
        .copied()
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.scan(expression)?;
    v.token(";")
}

pub fn visit_jump<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>, keyword: &str) -> Visited {
    v.sync(node)?;
    v.builder.open(PLUS_FOUR);
    v.token(keyword)?;
    if let Some(label) = named_children(node).first().copied() {
        v.builder.break_op(" ", Indent::ZERO);
        v.token(v.text(label))?;
    }
    if keyword == "break" {
        v.builder.close();
        v.token(";")
    } else {
        v.token(";")?;
        v.builder.close();
        Ok(())
    }
}

pub fn visit_if<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let mut conditions = Vec::new();
    let mut consequences = Vec::new();
    let mut current = node;
    let alternative = loop {
        let (Some(condition), Some(consequence)) = (
            current.child_by_field_name("condition"),
            current.child_by_field_name("consequence"),
        ) else {
            return Err(Visitor::unsupported(current));
        };
        conditions.push(condition);
        consequences.push(consequence);
        match current.child_by_field_name("alternative") {
            Some(alternative) if alternative.kind() == "if_statement" => current = alternative,
            other => break other,
        }
    };
    v.builder.open(ZERO);
    let mut following_block = false;
    let count = conditions.len();
    for (position, (condition, consequence)) in conditions.iter().zip(&consequences).enumerate() {
        if position > 0 {
            if following_block {
                v.builder.space();
            } else {
                v.builder.forced_break();
            }
            v.token("else")?;
            v.builder.space();
        }
        v.token("if")?;
        v.builder.space();
        v.token("(")?;
        v.scan(skip_paren(*condition))?;
        v.token(")")?;
        let only_clause = count == 1 && alternative.is_none();
        let trailing_clauses = position.saturating_add(1) < count || alternative.is_some();
        visit_statement(
            v,
            *consequence,
            BlockOptions {
                collapse_empty: only_clause,
                leading: BlankLines::Preserve,
                trailing: BlankLines::preserved_if(trailing_clauses),
            },
        )?;
        following_block = is_block(*consequence);
    }
    if let Some(alternative) = alternative {
        if following_block {
            v.builder.space();
        } else {
            v.builder.forced_break();
        }
        v.token("else")?;
        visit_statement(
            v,
            alternative,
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

pub fn visit_labeled<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let children = named_children(node);
    let (Some(label), Some(statement)) = (children.first().copied(), children.get(1).copied()) else {
        return Err(Visitor::unsupported(node));
    };
    v.builder.open(ZERO);
    v.token(v.text(label))?;
    v.token(":")?;
    v.builder.forced_break();
    v.builder.close();
    v.scan(statement)
}

pub fn visit_synchronized<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let children = named_children(node);
    let (Some(expression), Some(body)) = (children.first().copied(), node.child_by_field_name("body")) else {
        return Err(Visitor::unsupported(node));
    };
    v.token("synchronized")?;
    v.builder.space();
    v.token("(")?;
    v.builder.open(PLUS_FOUR);
    v.builder.break_op("", Indent::ZERO);
    v.scan(skip_paren(expression))?;
    v.builder.close();
    v.token(")")?;
    v.builder.space();
    visit_block(v, body, PLAIN_BLOCK)
}

pub fn visit_assert<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let children = named_children(node);
    let condition = children
        .first()
        .copied()
        .ok_or_else(|| Visitor::unsupported(node))?;
    let detail = children.get(1).copied();
    v.builder.open(ZERO);
    v.token("assert")?;
    v.builder.space();
    v.builder.open(if detail.is_none() { ZERO } else { PLUS_FOUR });
    v.scan(condition)?;
    if let Some(detail) = detail {
        v.builder.break_op(" ", Indent::ZERO);
        v.token(":")?;
        v.builder.space();
        v.scan(detail)?;
    }
    v.builder.close();
    v.builder.close();
    v.token(";")
}
